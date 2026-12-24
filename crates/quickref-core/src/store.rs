mod navigation;
mod picker_cache;
pub use picker_cache::PickerCache;

use crate::{
    LocalTarget, Result, SymbolMatch, archive, at, format, invalid, render, symbol_search,
};
use cap_std::{ambient_authority, fs::Dir};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, functions::FunctionFlags, params};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const PICKER_LIMIT: usize = 40;

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub version: String,
    pub attribution: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub id: String,
    pub source_id: String,
    pub source: String,
    pub version: String,
    pub name: String,
    pub kind: String,
    pub imported: bool,
}

#[derive(Debug, Serialize)]
pub struct BrowsePage {
    pub entries: Vec<Hit>,
    pub has_more: bool,
}

/// Sanitized HTML and exact navigation metadata for the native reader.
#[derive(Debug)]
pub struct Document {
    pub html: String,
    pub fragment: Option<String>,
    pub attribution: String,
    pub outline: Vec<Hit>,
    pub outline_fragments: Vec<Option<String>>,
    pub path: String,
    pub linked_symbol: Option<Hit>,
}

pub struct Library {
    pub(crate) root: PathBuf,
    content: PathBuf,
    db: Connection,
}

fn hit(row: &Row<'_>) -> rusqlite::Result<Hit> {
    Ok(Hit {
        id: format!("installed-{}", row.get::<_, i64>(0)?),
        source_id: row.get(5)?,
        source: row.get(1)?,
        version: row.get(2)?,
        name: row.get(3)?,
        kind: row.get(4)?,
        imported: true,
    })
}

fn rank(name: &str, term: &str) -> Option<u8> {
    if name == term {
        return Some(0);
    }
    if name.starts_with(term) {
        return Some(1);
    }
    if name.contains(term) {
        return Some(2);
    }
    // Ordered subsequence matching, starting at two characters to avoid noise.
    if term.chars().count() < 2 {
        return None;
    }
    let mut haystack = name.chars();
    term.chars()
        .all(|needle| haystack.any(|c| c == needle))
        .then_some(3)
}

fn installed_id(symbol: &str) -> Result<i64> {
    symbol
        .strip_prefix("installed-")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| invalid("Invalid installed symbol id"))
}

impl Library {
    pub fn open(root: &Path) -> Result<Self> {
        let content = root.join("content");
        at(&content, fs::create_dir_all(&content))?;
        let db = Connection::open(root.join("library.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS sources (
                key INTEGER PRIMARY KEY, slug TEXT NOT NULL, name TEXT NOT NULL,
                version TEXT NOT NULL, attribution TEXT NOT NULL, folder TEXT NOT NULL UNIQUE,
                UNIQUE(slug, version)
            );
            CREATE TABLE IF NOT EXISTS symbols (
                id INTEGER PRIMARY KEY, source_key INTEGER NOT NULL REFERENCES sources(key),
                name TEXT NOT NULL, folded TEXT NOT NULL, kind TEXT NOT NULL,
                page TEXT NOT NULL, fragment TEXT
            );
            -- Preserve installed IDs across removals, including in pre-CLI libraries.
            CREATE TABLE IF NOT EXISTS symbol_sequence AS SELECT coalesce(max(id), 0) AS last_id FROM symbols;
            CREATE INDEX IF NOT EXISTS symbols_page ON symbols(source_key, page);
            CREATE INDEX IF NOT EXISTS symbols_browse ON symbols(source_key, folded);
            CREATE INDEX IF NOT EXISTS symbols_picker_browse ON symbols(folded);
            CREATE TABLE IF NOT EXISTS picker_scope (
                slot INTEGER PRIMARY KEY CHECK (slot=1),
                source_key INTEGER NOT NULL REFERENCES sources(key) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS reader_page (
                slot INTEGER PRIMARY KEY CHECK (slot=1),
                symbol_id INTEGER NOT NULL REFERENCES symbols(id) ON DELETE CASCADE,
                page TEXT, fragment TEXT
            );
            CREATE TABLE IF NOT EXISTS reader_offset (
                slot INTEGER PRIMARY KEY REFERENCES reader_page(slot) ON DELETE CASCADE,
                block INTEGER NOT NULL, pixels REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS picker_recent (
                symbol_id INTEGER PRIMARY KEY REFERENCES symbols(id) ON DELETE CASCADE,
                opened INTEGER NOT NULL
            );",
        )?;
        let mut library = Self::with_connection(root, db)?;
        library.migrate_navigation()?;
        Ok(library)
    }

    /// Open an existing index without creating directories or modifying the schema.
    pub fn open_read_only(root: &Path) -> Result<Option<Self>> {
        let path = root.join("library.sqlite3");
        match fs::metadata(&path) {
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return at(path, Err(error)),
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(5))?;
        Self::with_connection(root, db).map(Some)
    }

    fn with_connection(root: &Path, db: Connection) -> Result<Self> {
        db.create_scalar_function(
            "symbol_rank",
            2,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| Ok(rank(ctx.get_raw(0).as_str()?, ctx.get_raw(1).as_str()?)),
        )?;
        db.create_scalar_function(
            "picker_matches",
            2,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let folded = ctx.get_raw(0).as_str()?;
                let term = ctx.get_raw(1).as_str()?;
                Ok(symbol_search::matches(folded, term))
            },
        )?;
        db.create_scalar_function(
            "picker_rank",
            4,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                Ok(symbol_search::score(
                    ctx.get_raw(0).as_str()?,
                    ctx.get_raw(1).as_str()?,
                    ctx.get_raw(2).as_str()?,
                    ctx.get_raw(3).as_str()?,
                ))
            },
        )?;
        Ok(Self {
            root: root.to_path_buf(),
            content: root.join("content"),
            db,
        })
    }

    pub fn import(&mut self, path: &Path) -> Result<Source> {
        if archive::supported(path) && at(path, fs::symlink_metadata(path))?.is_file() {
            let temporary = at(&self.root, tempfile::tempdir_in(&self.root))?;
            let extracted = temporary.path().join("extracted");
            archive::extract(path, &extracted)?;
            let source = if extracted.join("manifest.json").is_file() {
                extracted
            } else {
                archive::find_docset(&extracted)?
            };
            return self.import_directory(&source, || {});
        }
        self.import_directory(path, || {})
    }

    pub(crate) fn import_directory(
        &mut self,
        path: &Path,
        indexing: impl FnOnce(),
    ) -> Result<Source> {
        let (pack, pages) = format::load(path)?;
        let manifest = pack.manifest;
        let source = Source {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            attribution: manifest.attribution,
        };
        let temp = at(
            &self.content,
            tempfile::Builder::new()
                .prefix("pack-")
                .tempdir_in(&self.content),
        )?;
        let folder = temp
            .path()
            .file_name()
            .expect("tempfile has name")
            .to_string_lossy();
        let dest = temp.path().join("pages");
        format::copy_pages(&pages, &dest)?;
        // Check the installed snapshot too, in case the source changed during import.
        let snapshot = at(&dest, Dir::open_ambient_dir(&dest, ambient_authority()))?;
        let mut seen = std::collections::HashSet::new();
        for symbol in &pack.symbols {
            if seen.insert(&symbol.page)
                && format::regular(&snapshot, &symbol.page)? > format::MAX_HTML
            {
                return Err(invalid(format!(
                    "HTML page is too large: {:?}",
                    symbol.page
                )));
            }
        }
        let navigation = match pack.navigation {
            Some(bytes) => crate::navigation::validate(&bytes, &snapshot)?,
            None => crate::navigation::legacy(&snapshot),
        };
        indexing();
        let tx = self.db.transaction()?;
        if tx.execute("INSERT INTO sources(slug,name,version,attribution,folder) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(slug,version) DO NOTHING", params![source.id, source.name, source.version, source.attribution, folder])? == 0 {
            return Err(invalid(format!("{} {} is already installed (source id: {})", source.name, source.version, source.id)));
        }
        let key = tx.last_insert_rowid();
        {
            // Reserve IDs under the same write transaction. An older desktop may
            // also have inserted rows without advancing the sequence.
            let mut id: i64 = tx.query_row(
                "UPDATE symbol_sequence SET last_id = max(last_id, coalesce((SELECT max(id) FROM symbols), 0)) + ?1 RETURNING last_id - ?1",
                [pack.symbols.len() as i64],
                |row| row.get(0),
            )?;
            let mut insert = tx.prepare("INSERT INTO symbols(id,source_key,name,folded,kind,page,fragment) VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
            for symbol in pack.symbols {
                id += 1;
                insert.execute(params![
                    id,
                    key,
                    symbol.name,
                    symbol.name.to_lowercase(),
                    symbol.kind,
                    symbol.page,
                    symbol.fragment
                ])?;
            }
        }
        navigation::insert(&tx, key, navigation)?;
        // Keep the finished content before publishing the index. A failed
        // commit leaves no visible source and discards the unreferenced copy.
        let dest = temp.keep();
        if let Err(error) = tx.commit() {
            let _ = fs::remove_dir_all(dest);
            return Err(error.into());
        }
        Ok(source)
    }

    /// Unpublish one installed copy, never the original import path. Commit the
    /// index first: a failed transaction must not destroy a readable docset.
    pub fn remove_version(&mut self, slug: &str, version: &str) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (key, folder): (i64, String) = tx
            .query_row(
                "SELECT key,folder FROM sources WHERE slug=?1 AND version=?2",
                params![slug, version],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| invalid("This version is not installed"))?;
        if !folder.strip_prefix("pack-").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        }) {
            return Err(invalid("Unexpected installed folder name"));
        }
        let dir = at(
            &self.content,
            Dir::open_ambient_dir(&self.content, ambient_authority()),
        )?;
        tx.execute("DELETE FROM symbols WHERE source_key=?1", [key])?;
        tx.execute("DELETE FROM sources WHERE key=?1", [key])?;
        tx.commit()?;
        match dir.remove_dir_all(&folder) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(invalid(format!(
                "Uninstalled, but could not clean up {folder}: {e}"
            ))),
        }
    }

    pub fn sources(&self) -> Result<Vec<Source>> {
        let mut stmt = self.db.prepare("SELECT slug,name,version,attribution FROM sources ORDER BY name COLLATE NOCASE,slug,version")?;
        let rows = stmt.query_map([], |r| {
            Ok(Source {
                id: r.get(0)?,
                name: r.get(1)?,
                version: r.get(2)?,
                attribution: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn search(&self, query: &str, selected: Option<&str>) -> Result<Vec<Hit>> {
        if query.len() > 4096 {
            return Ok(vec![]);
        }
        let query = query.trim().to_lowercase();
        let sources = self.sources()?;
        let (scope, term) = match query.split_once(':') {
            Some((prefix, term))
                if !term.starts_with(':')
                    && sources
                        .iter()
                        .any(|s| s.id == prefix || s.name.to_lowercase() == prefix) =>
            {
                (Some(prefix), term.trim())
            }
            _ => (selected, query.as_str()),
        };
        let slugs: Vec<_> = sources
            .iter()
            .filter(|s| scope.is_none_or(|value| s.id == value || s.name.to_lowercase() == value))
            .map(|s| s.id.as_str())
            .collect();
        // Source identifiers cannot contain commas. An explicitly selected slug
        // takes precedence over a matching display name in the source selector.
        let exact = scope.filter(|value| slugs.contains(value));
        let scoped = scope.map(|_| exact.map(str::to_owned).unwrap_or_else(|| slugs.join(",")));
        self.ranked(term, scoped.as_deref(), None)
    }

    /// Search one exact installation before ranking and limiting. A colon here
    /// belongs to the symbol, not a directive to switch installations.
    pub fn search_version(&self, query: &str, slug: &str, version: &str) -> Result<Vec<Hit>> {
        if query.len() > 4096 || slug.contains(',') {
            return Ok(vec![]);
        }
        self.ranked(&query.trim().to_lowercase(), Some(slug), Some(version))
    }

    /// Ranked picker results. An explicit scope selects one installation and
    /// treats colons literally; otherwise a known `source:query` prefix can scope
    /// all versions of a source without interfering with `Type::method`.
    pub fn search_picker(&self, query: &str, scope: Option<&Source>) -> Result<Vec<SymbolMatch>> {
        self.search_picker_in(
            query,
            scope.map(|s| (s.id.as_str(), Some(s.version.as_str()))),
        )
    }

    /// Apply an exact source ID and optional version before ranking and limiting.
    pub fn search_picker_in(
        &self,
        query: &str,
        scope: Option<(&str, Option<&str>)>,
    ) -> Result<Vec<SymbolMatch>> {
        if query.len() > 4096 || scope.is_some_and(|(id, _)| id.contains(',')) {
            return Ok(vec![]);
        }
        let mut query = query.trim();
        let mut slug = scope.map(|(id, _)| id);
        let version = scope.and_then(|(_, version)| version);
        let sources;
        let mut slugs = None;
        if scope.is_none()
            && let Some((prefix, term)) = query.split_once(':')
            && !term.starts_with(':')
        {
            sources = self.sources()?;
            let key = prefix.to_lowercase();
            if let Some(source) = sources.iter().find(|s| s.id == key) {
                slug = Some(source.id.as_str());
                query = term.trim();
            } else {
                let matching: Vec<_> = sources
                    .iter()
                    .filter(|s| s.name.to_lowercase() == key)
                    .map(|s| s.id.as_str())
                    .collect();
                if !matching.is_empty() {
                    slugs = Some(matching.join(","));
                    query = term.trim();
                }
            }
        }
        let term = query.to_lowercase();
        let filter = match (slug, version, slugs.as_ref()) {
            (Some(_), Some(_), _) => "s.slug=:slug AND s.version=:version AND",
            (Some(_), None, _) => "s.slug=:slug AND",
            (_, _, Some(_)) => "instr(',' || :slugs || ',', ',' || s.slug || ',') > 0 AND",
            _ => "",
        };
        let (ranking, eligible, order) = if term.is_empty() {
            // Browse directly in index order instead of scoring and sorting the library.
            ("", "1", "i.folded,i.id")
        } else {
            (
                ",picker_rank(i.name,i.folded,:query,:term) AS rank",
                // Filtering on rank would score every match twice. Check only
                // eligibility here, using native substring search for one character.
                if term.chars().count() == 1 {
                    "instr(i.folded,:term) > 0"
                } else {
                    "picker_matches(i.folded,:term)"
                },
                "rank,length(i.name),i.folded,s.slug,s.version,i.id",
            )
        };
        // Broad global queries need the original names for scoring. Avoid
        // random table lookups from a scan of the folded-name browse index.
        let scan = if filter.is_empty() && !term.is_empty() {
            "NOT INDEXED"
        } else {
            ""
        };
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug{ranking}
             FROM sources s JOIN symbols i {scan} ON s.key=i.source_key
             WHERE {filter} {eligible} ORDER BY {order} LIMIT {PICKER_LIMIT}"
        ))?;
        let mut bindings: Vec<(&str, &dyn rusqlite::ToSql)> = Vec::with_capacity(4);
        if !term.is_empty() {
            bindings.extend([(":query", &query as &dyn rusqlite::ToSql), (":term", &term)]);
        }
        if let Some(slug) = slug.as_ref() {
            bindings.push((":slug", slug));
        }
        if let Some(version) = version.as_ref() {
            bindings.push((":version", version));
        }
        if let Some(slugs) = slugs.as_ref() {
            bindings.push((":slugs", slugs));
        }
        let rows = stmt.query_map(bindings.as_slice(), hit)?;
        let mut results = rows
            .map(|row| {
                let hit = row?;
                let ranges = if term.is_empty() {
                    vec![]
                } else {
                    symbol_search::ranges(&hit.name, query, &term)
                };
                Ok(SymbolMatch { hit, ranges })
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        results.extend(self.ancestor_matches(
            &term,
            slug.or(slugs.as_deref()),
            version,
            PICKER_LIMIT - results.len(),
        )?);
        Ok(results)
    }

    // Only fill unused slots: even a fuzzy name match outranks an ancestor
    // match. Stream the preorder tree so aliases need no materialized paths.
    fn ancestor_matches(
        &self,
        term: &str,
        scoped: Option<&str>,
        version: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SymbolMatch>> {
        if limit == 0 || !term.contains(char::is_whitespace) || !self.has_navigation_table()? {
            return Ok(vec![]);
        }
        let mut stmt = self.db.prepare_cached(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug,n.id,n.parent,n.title,i.folded
             FROM navigation n JOIN sources s ON s.key=n.source_key
             LEFT JOIN symbols i ON i.id=n.symbol_id AND i.source_key=s.key
             WHERE (?1 IS NULL OR instr(',' || ?1 || ',', ',' || s.slug || ',') > 0)
               AND (?2 IS NULL OR s.version=?2)
             ORDER BY n.source_key,n.position",
        )?;
        let mut rows = stmt.query(params![scoped, version])?;
        let mut path: Vec<(String, String)> = Vec::new();
        let mut best: Vec<(i64, Hit, &str)> = Vec::new();
        while let Some(row) = rows.next()? {
            let text = |column: usize| -> rusqlite::Result<_> {
                Ok(row.get_ref(column)?.as_str_or_null()?)
            };
            let parent = text(7)?;
            while path
                .last()
                .is_some_and(|(id, _)| Some(id.as_str()) != parent)
            {
                path.pop();
            }
            if !path.is_empty()
                && let (Some(name), Some(folded)) = (text(3)?, text(9)?)
                && let Some((rank, suffix)) = symbol_search::ancestor_match(
                    name,
                    folded,
                    term,
                    path.iter().map(|(_, title)| title.as_str()),
                )
            {
                // Keep publisher order on ties and show each destination once.
                let at = best.partition_point(|(score, _, _)| *score <= rank);
                if at < limit {
                    let hit = hit(row)?;
                    if !best.iter().any(|(_, other, _)| hit.id == other.id) {
                        best.insert(at, (rank, hit, suffix));
                        best.truncate(limit);
                    }
                }
            }
            path.push((row.get(6)?, row.get::<_, String>(8)?.to_lowercase()));
        }
        Ok(best
            .into_iter()
            .map(|(_, hit, suffix)| SymbolMatch {
                ranges: symbol_search::ranges(&hit.name, suffix, suffix),
                hit,
            })
            .collect())
    }

    pub fn remember_offset(&self, block: usize, pixels: f32) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO reader_offset VALUES(1,?1,?2)",
            params![block as i64, pixels],
        )?;
        Ok(())
    }

    pub fn last_offset(&self) -> Result<Option<(usize, f32)>> {
        Ok(self
            .db
            .query_row(
                "SELECT block,pixels FROM reader_offset WHERE slot=1",
                [],
                |r| Ok((r.get::<_, u32>(0)? as usize, r.get(1)?)),
            )
            .optional()?)
    }

    // REPLACE deletes the previous slot, cascading to its stale offset.
    pub fn remember_page(&self, symbol: &str, target: Option<&LocalTarget>) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO reader_page(slot,symbol_id,page,fragment) VALUES(1,?1,?2,?3)",
            params![
                installed_id(symbol)?,
                target.map(|t| &t.path),
                target.and_then(|t| t.fragment.as_ref())
            ],
        )?;
        Ok(())
    }

    pub fn last_page(&self) -> Result<Option<(Hit, Option<LocalTarget>)>> {
        Ok(self.db.query_row(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug,r.page,r.fragment FROM reader_page r
             JOIN symbols i ON i.id=r.symbol_id JOIN sources s ON s.key=i.source_key WHERE r.slot=1",
            [], |row| {
                let path: Option<String> = row.get(6)?;
                let fragment = row.get(7)?;
                Ok((hit(row)?, path.map(|path| LocalTarget { path, fragment })))
            }).optional()?)
    }

    pub fn picker_scope(&self) -> Result<Option<Source>> {
        Ok(self
            .db
            .query_row(
                "SELECT s.slug,s.name,s.version,s.attribution FROM sources s
             JOIN picker_scope p ON p.source_key=s.key WHERE p.slot=1",
                [],
                |r| {
                    Ok(Source {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        version: r.get(2)?,
                        attribution: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn remember_picker_scope(&self, source: &Source) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO picker_scope(slot, source_key)
             SELECT 1,key FROM sources WHERE slug=?1 AND version=?2",
            params![source.id, source.version],
        )?;
        Ok(())
    }

    /// Show at most four recent symbols for the active scope. Foreign keys tie
    /// these rows to the installation so removal cannot leave stale symbol IDs.
    pub fn picker_recents(&self, scope: Option<&Source>) -> Result<Vec<SymbolMatch>> {
        let (slug, version) = scope
            .map(|s| (Some(&s.id), Some(&s.version)))
            .unwrap_or_default();
        let mut stmt = self.db.prepare_cached(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug FROM picker_recent r
             JOIN symbols i ON i.id=r.symbol_id JOIN sources s ON s.key=i.source_key
             WHERE (?1 IS NULL OR (s.slug=?1 AND s.version=?2)) ORDER BY r.opened DESC LIMIT 4",
        )?;
        let rows = stmt.query_map(params![slug, version], hit)?;
        Ok(rows
            .map(|row| {
                Ok(SymbolMatch {
                    hit: row?,
                    ranges: vec![],
                })
            })
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn remember_picker_symbol(&mut self, symbol: &str) -> Result<()> {
        let id = installed_id(symbol)?;
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO picker_recent(symbol_id, opened)
             SELECT ?1,coalesce(max(opened),0)+1 FROM picker_recent",
            [id],
        )?;
        tx.execute(
            "DELETE FROM picker_recent WHERE symbol_id IN
             (SELECT symbol_id FROM picker_recent ORDER BY opened DESC LIMIT -1 OFFSET 32)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Resolve by symbol ID rather than a possibly ambiguous display name.
    pub fn symbol_source(&self, symbol: &str) -> Result<Source> {
        let id = installed_id(symbol)?;
        Ok(self.db.query_row("SELECT s.slug,s.name,s.version,s.attribution FROM sources s JOIN symbols i ON i.source_key=s.key WHERE i.id=?1", [id], |r| Ok(Source { id:r.get(0)?,name:r.get(1)?,version:r.get(2)?,attribution:r.get(3)? }))?)
    }

    /// Resolve a CLI or quicklink `show` target without guessing between overloads.
    pub fn show_candidates(&self, target: &str) -> Result<Vec<Hit>> {
        let Some((scope, name)) = target.split_once(':') else {
            return Ok(self.symbol(installed_id(target)?)?.into_iter().collect());
        };
        let (source, version) = scope
            .split_once('@')
            .map_or((scope, None), |(s, v)| (s, Some(v)));
        if source.is_empty() || version == Some("") || name.trim().is_empty() {
            return Err(invalid(
                "Invalid reference. Expected SOURCE[@VERSION]:SYMBOL.",
            ));
        }
        self.exact_symbols(source, version, name)
    }

    /// Return every case-sensitive match, including overloads and distinct versions.
    pub fn exact_symbols(
        &self,
        source: &str,
        version: Option<&str>,
        name: &str,
    ) -> Result<Vec<Hit>> {
        // Keep sources first so each installation probes symbols_browse by both keys.
        let mut stmt = self.db.prepare(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug
             FROM sources s CROSS JOIN symbols i ON i.source_key=s.key
             WHERE s.slug=?1 AND (?2 IS NULL OR s.version=?2)
               AND i.folded=?3 AND i.name=?4
             ORDER BY s.version,i.id",
        )?;
        let rows = stmt.query_map(params![source, version, name.to_lowercase(), name], hit)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Resolve a unique, case-sensitive symbol in the installation containing `from`.
    /// Some indexes record `io.Writer`, others `Writer` on the `io` page.
    pub fn reference(&self, from: &str, name: &str) -> Result<Option<Hit>> {
        let split = name.rsplit_once('.').or_else(|| name.rsplit_once("::"));
        let (prefix, member) = split.unwrap_or(("", name));
        let mut stmt = self.db.prepare_cached(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug,i.page FROM symbols origin
             JOIN symbols i ON i.source_key=origin.source_key JOIN sources s ON s.key=i.source_key
             WHERE origin.id=?1 AND i.folded IN (?2,?3) AND i.name IN (?4,?5)
             ORDER BY i.name=?4 DESC, i.id",
        )?;
        let mut rows = stmt.query(params![
            from.strip_prefix("installed-")
                .and_then(|id| id.parse::<i64>().ok())
                .ok_or_else(|| invalid("Invalid installed symbol id"))?,
            name.to_lowercase(),
            member.to_lowercase(),
            name,
            member
        ])?;
        let mut found = None;
        while let Some(row) = rows.next()? {
            let candidate = hit(row)?;
            if candidate.name != name {
                if found.as_ref().is_some_and(|h: &Hit| h.name == name) {
                    break;
                }
                let path: String = row.get(6)?;
                if Path::new(&path).file_stem().and_then(|s| s.to_str()) != Some(prefix) {
                    continue;
                }
            }
            if found.is_some() {
                return Ok(None);
            }
            found = Some(candidate);
        }
        Ok(found.filter(|h| h.id != from))
    }

    fn ranked(&self, term: &str, scoped: Option<&str>, version: Option<&str>) -> Result<Vec<Hit>> {
        let mut stmt = self.db.prepare(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug,symbol_rank(i.folded,?1) AS rank
            FROM symbols i JOIN sources s ON s.key=i.source_key
            WHERE (?2 IS NULL OR instr(',' || ?2 || ',', ',' || s.slug || ',') > 0)
              AND (?3 IS NULL OR s.version=?3) AND rank IS NOT NULL
            ORDER BY rank, length(i.name), i.folded, s.slug, s.version, i.id LIMIT ?4",
        )?;
        let rows = stmt.query_map(params![term, scoped, version, PICKER_LIMIT as i64], hit)?;
        let mut results = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        results.extend(
            self.ancestor_matches(term, scoped, version, PICKER_LIMIT - results.len())?
                .into_iter()
                .map(|m| m.hit),
        );
        Ok(results)
    }

    /// Browse one installed version in case-folded name order, with stable ties.
    pub fn browse(&self, source: &str, version: &str, page: u32) -> Result<BrowsePage> {
        const PAGE_SIZE: u32 = 50;
        let mut stmt = self.db.prepare(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug FROM sources s JOIN symbols i ON i.source_key=s.key
            WHERE s.slug=?1 AND s.version=?2 ORDER BY i.folded,i.id LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(
            params![
                source,
                version,
                PAGE_SIZE + 1,
                i64::from(page) * i64::from(PAGE_SIZE)
            ],
            hit,
        )?;
        let mut entries = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = entries.len() > PAGE_SIZE as usize;
        entries.truncate(PAGE_SIZE as usize);
        Ok(BrowsePage { entries, has_more })
    }

    pub fn symbol(&self, id: i64) -> Result<Option<Hit>> {
        Ok(self.db.query_row(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug FROM symbols i JOIN sources s ON s.key=i.source_key WHERE i.id=?1",
            [id], hit,
        ).optional()?)
    }

    /// Open an index entry or a normalized link within the same installation.
    pub fn document(&self, id: &str, target: Option<LocalTarget>) -> Result<Document> {
        let id = installed_id(id)?;
        let (key, folder, page, fragment, attribution): (i64, String, String, Option<String>, String) = self.db.query_row(
            "SELECT s.key,s.folder,i.page,i.fragment,s.attribution FROM symbols i JOIN sources s ON s.key=i.source_key WHERE i.id=?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?.ok_or_else(|| invalid("Installed symbol not found"))?;
        let (page, fragment, active) = if let Some(target) = target {
            let path = if format::html_page(&target.path) {
                target.path
            } else {
                // DevDocs exports extensionless page keys and installs them as .html files.
                format!("{}.html", target.path)
            };
            let active = self.db.query_row(
                "SELECT id FROM symbols WHERE source_key=?1 AND page=?2 AND fragment IS ?3 ORDER BY id LIMIT 1",
                params![key, path, target.fragment], |r| r.get(0),
            ).optional()?;
            (path, target.fragment, active)
        } else {
            (page, fragment, Some(id))
        };
        // Include the current symbol even on very large pages, but display
        // the resulting outline in index order.
        let mut stmt = self.db.prepare("SELECT id,name,version,symbol,kind,slug,fragment FROM (
            SELECT i.id,s.name,s.version,i.name AS symbol,i.kind,s.slug,i.fragment FROM symbols i JOIN sources s ON s.key=i.source_key
            WHERE i.source_key=?1 AND i.page=?2 ORDER BY (i.id=?3) DESC,i.id LIMIT 500
        ) ORDER BY id")?;
        let rows = stmt.query_map(params![key, page, active.unwrap_or(-1)], |r| {
            Ok((hit(r)?, r.get::<_, Option<String>>(6)?))
        })?;
        let (outline, outline_fragments): (Vec<_>, Vec<_>) = rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .unzip();
        let root = at(
            &self.content,
            Dir::open_ambient_dir(&self.content, ambient_authority()),
        )?;
        let dir = at(&folder, root.open_dir(Path::new(&folder).join("pages")))?;
        let html = render::page(&dir, &page)?;
        let linked_symbol = active.and_then(|id| {
            let id = format!("installed-{id}");
            outline.iter().find(|hit| hit.id == id).cloned()
        });
        Ok(Document {
            html,
            fragment,
            attribution,
            outline,
            outline_fragments,
            path: page,
            linked_symbol,
        })
    }
}
