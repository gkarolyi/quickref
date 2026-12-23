use super::Library;
use crate::{NavigationNode, Result, navigation};
use cap_std::{ambient_authority, fs::Dir};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{collections::HashMap, path::Path};

fn table_exists(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='navigation')",
        [],
        |row| row.get(0),
    )?)
}

impl Library {
    pub(crate) fn has_navigation_table(&self) -> Result<bool> {
        table_exists(&self.db)
    }

    pub(super) fn migrate_navigation(&mut self) -> Result<()> {
        if self.has_navigation_table()? {
            return Ok(());
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Another opener may already have migrated while we waited for the lock.
        if table_exists(&tx)? {
            return Ok(());
        }
        tx.execute_batch(
            "CREATE TABLE navigation (
                source_key INTEGER NOT NULL REFERENCES sources(key) ON DELETE CASCADE,
                position INTEGER NOT NULL, id TEXT NOT NULL, parent TEXT, title TEXT NOT NULL,
                target TEXT, symbol_id INTEGER REFERENCES symbols(id) ON DELETE SET NULL,
                PRIMARY KEY(source_key,id), UNIQUE(source_key,position)
            );
            CREATE INDEX navigation_symbol ON navigation(symbol_id);",
        )?;
        {
            let mut stmt = tx.prepare("SELECT key,folder FROM sources")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let nodes = installed_legacy(&self.content, &row.get::<_, String>(1)?);
                insert(&tx, row.get(0)?, nodes)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Contents for one exact installed version in preorder, or an empty list
    /// when the installation is absent or has no navigation metadata.
    pub fn navigation(&self, source_id: &str, version: &str) -> Result<Vec<NavigationNode>> {
        if !self.has_navigation_table()? {
            // Read-only clients cannot migrate an older desktop's library.
            let source: Option<(i64, String)> = self
                .db
                .query_row(
                    "SELECT key,folder FROM sources WHERE slug=?1 AND version=?2",
                    params![source_id, version],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((key, folder)) = source else {
                return Ok(vec![]);
            };
            let mut nodes = installed_legacy(&self.content, &folder);
            associate(&self.db, key, &mut nodes)?;
            return Ok(nodes);
        }
        let mut stmt = self.db.prepare(
            "SELECT n.id,n.parent,n.title,n.target,n.symbol_id FROM sources s
             JOIN navigation n ON n.source_key=s.key
             WHERE s.slug=?1 AND s.version=?2 ORDER BY n.position",
        )?;
        let rows = stmt.query_map(params![source_id, version], |row| {
            Ok(NavigationNode {
                id: row.get(0)?,
                parent: row.get(1)?,
                title: row.get(2)?,
                target: row.get(3)?,
                symbol_id: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn installed_legacy(content: &Path, folder: &str) -> Vec<NavigationNode> {
    Dir::open_ambient_dir(content, ambient_authority())
        .and_then(|root| root.open_dir(Path::new(folder).join("pages")))
        .map(|pages| navigation::legacy(&pages))
        .unwrap_or_default()
}

// Match decoded targets once per installation, including aliases. Like
// Library::document, pick the first symbol when several share a destination.
fn associate(db: &Connection, key: i64, nodes: &mut [NavigationNode]) -> Result<()> {
    let mut pending = HashMap::new();
    for node in nodes {
        if let Some(target) = node.target.as_deref().and_then(navigation::target) {
            pending
                .entry((target.path, target.fragment))
                .or_insert_with(Vec::new)
                .push(node);
        }
    }
    if !pending.is_empty() {
        let mut stmt =
            db.prepare("SELECT id,page,fragment FROM symbols WHERE source_key=?1 ORDER BY id")?;
        let mut rows = stmt.query([key])?;
        while let Some(row) = rows.next()? {
            if let Some(matches) = pending.remove(&(row.get(1)?, row.get(2)?)) {
                for node in matches {
                    node.symbol_id = Some(row.get(0)?);
                }
                if pending.is_empty() {
                    break;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn insert(db: &Connection, key: i64, mut nodes: Vec<NavigationNode>) -> Result<()> {
    if nodes.is_empty() {
        return Ok(());
    }
    associate(db, key, &mut nodes)?;
    let mut insert = db.prepare(
        "INSERT INTO navigation(source_key,position,id,parent,title,target,symbol_id)
         VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?;
    for (position, node) in nodes.into_iter().enumerate() {
        insert.execute(params![
            key,
            position as i64,
            node.id,
            node.parent,
            node.title,
            node.target,
            node.symbol_id
        ])?;
    }
    Ok(())
}
