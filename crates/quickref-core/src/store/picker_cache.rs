use super::{Library, PICKER_LIMIT, Source, hit};
use crate::{Result, SymbolMatch, symbol_search};
use rusqlite::Connection;
use std::{
    collections::{BinaryHeap, HashMap},
    path::PathBuf,
};

/// Optional per-reader acceleration for repeated global searches. Scoped and
/// directive queries keep using the source indexes and parser in Library.
#[derive(Default)]
pub struct PickerCache {
    root: PathBuf,
    installations: Vec<(i64, String)>,
    index: Option<Index>,
}

// Bound the large allocations even when the library contains huge names.
const MAX_ROWS: usize = 2 << 20;
const MAX_TEXT: usize = 64 << 20;

struct Entry {
    id: i64,
    source: u32,
    start: u32,
}

#[derive(Default)]
struct Index {
    text: String,
    entries: Vec<Entry>,
    // One 64-symbol block per row, one bitset per ASCII letter. Ignoring
    // other characters here can only add candidates, never drop a match.
    letters: Vec<[u64; 26]>,
    previous: String,
    eligible: Vec<u64>,
}

impl PickerCache {
    // Installed packs are immutable. Even a reinstall with the same slug and
    // version gets a new folder. Source order supplies the SQL tie breaker.
    fn installations(db: &Connection) -> Result<Vec<(i64, String)>> {
        Ok(db
            .prepare("SELECT key,folder FROM sources ORDER BY slug,version")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Build once per installation set, remembering over-budget decisions too.
    /// Call on a background worker. A lookup need not wait for this operation.
    pub fn warm(&mut self, library: &Library) -> Result<()> {
        loop {
            let tx = library.db.unchecked_transaction()?;
            let installations = Self::installations(&tx)?;
            if self.root == library.root && self.installations == installations {
                return Ok(());
            }
            // Drop obsolete storage before allocating its replacement.
            *self = Self::default();
            let index = Index::load(&tx, &installations)?;
            tx.commit()?;
            // Validate against a fresh snapshot, not the one used for loading.
            if Self::installations(&library.db)? == installations {
                *self = Self {
                    root: library.root.clone(),
                    installations,
                    index,
                };
                return Ok(());
            }
        }
    }

    /// Whether a usable index (rather than an over-budget decision) was built.
    pub fn is_ready(&self) -> bool {
        self.index.is_some()
    }

    pub fn search(
        &mut self,
        library: &Library,
        query: &str,
        scope: Option<&Source>,
    ) -> Result<Vec<SymbolMatch>> {
        if let Some(results) = self.search_if_ready(library, query, scope)? {
            return Ok(results);
        }
        self.warm(library)?;
        match self.search_if_ready(library, query, scope)? {
            Some(results) => Ok(results),
            None => library.search_picker(query, scope),
        }
    }

    /// Never construct the index on this path. None requests a background
    /// refresh; an empty result set is Some(vec![]).
    pub fn search_if_ready(
        &mut self,
        library: &Library,
        query: &str,
        scope: Option<&Source>,
    ) -> Result<Option<Vec<SymbolMatch>>> {
        if scope.is_some()
            || query.len() > 4096
            || query.trim().is_empty()
            || query
                .trim()
                .split_once(':')
                .is_some_and(|(_, rest)| !rest.starts_with(':'))
        {
            return library.search_picker(query, scope).map(Some);
        }
        let query = query.trim();
        let tx = library.db.unchecked_transaction()?;
        if self.root != library.root || self.installations != Self::installations(&tx)? {
            return Ok(None);
        }
        let Some(index) = &mut self.index else {
            return library.search_picker(query, None).map(Some);
        };
        let term = query.to_lowercase();
        let ids = index.top(query, &term);
        let mut stmt = tx.prepare(
            "SELECT i.id,s.name,s.version,i.name,i.kind,s.slug
             FROM symbols i JOIN sources s ON i.source_key=s.key WHERE i.id=?1",
        )?;
        let mut results = ids
            .into_iter()
            .map(|id| {
                let hit = stmt.query_row([id], hit)?;
                let ranges = symbol_search::ranges(&hit.name, query, &term);
                Ok(SymbolMatch { hit, ranges })
            })
            .collect::<Result<Vec<_>>>()?;
        results.extend(library.ancestor_matches(
            &term,
            None,
            None,
            PICKER_LIMIT - results.len(),
        )?);
        Ok(Some(results))
    }
}

impl Index {
    fn load(db: &Connection, installations: &[(i64, String)]) -> Result<Option<Self>> {
        let count: i64 = db.query_row("SELECT count(*) FROM symbols", [], |r| r.get(0))?;
        if count > MAX_ROWS as i64 {
            return Ok(None);
        }
        let count = count as usize;
        let mut index = Self {
            entries: Vec::with_capacity(count),
            text: String::with_capacity((count * 32).next_power_of_two()),
            letters: Vec::with_capacity(count.div_ceil(64)),
            ..Self::default()
        };
        let mut stmt = db.prepare("SELECT id,source_key,name FROM symbols NOT INDEXED")?;
        let mut rows = stmt.query([])?;
        let sources: HashMap<_, _> = installations
            .iter()
            .enumerate()
            .map(|(rank, (key, _))| (*key, rank as u32))
            .collect();
        let mut last_source = None;
        while let Some(row) = rows.next()? {
            let key: i64 = row.get(1)?;
            let source = match last_source {
                Some((prev, source)) if prev == key => source,
                _ => {
                    let Some(&source) = sources.get(&key) else {
                        return Ok(None);
                    };
                    last_source = Some((key, source));
                    source
                }
            };
            let name: &str = row.get_ref(2)?.as_str().map_err(rusqlite::Error::from)?;
            let n = index.entries.len();
            let start = index.text.len();
            if start + name.len() > MAX_TEXT {
                return Ok(None);
            }
            index.entries.push(Entry {
                id: row.get(0)?,
                source,
                start: start as u32,
            });
            index.text.push_str(name);
            if n % 64 == 0 {
                index.letters.push([0; 26]);
            }
            let block = index.letters.last_mut().unwrap();
            let lower;
            let letters = if name.is_ascii() {
                name
            } else {
                lower = name.to_lowercase();
                &lower
            };
            for b in letters.bytes().filter(u8::is_ascii_alphabetic) {
                block[(b.to_ascii_lowercase() - b'a') as usize] |= 1 << (n % 64);
            }
        }
        index.eligible.resize(index.letters.len(), 0);
        Ok(Some(index))
    }

    fn top(&mut self, query: &str, term: &str) -> Vec<i64> {
        // Only a folded prefix extension can reuse the previous *complete*
        // eligibility set. Always rerank (including case-only edits).
        let extend = !self.previous.is_empty()
            && term.len() > self.previous.len()
            && term.starts_with(&self.previous);
        let mut letters = Vec::new();
        for b in term.bytes().filter(u8::is_ascii_lowercase) {
            let letter = (b - b'a') as usize;
            if !letters.contains(&letter) {
                letters.push(letter);
            }
        }
        // Same order as search_picker_in, including SQLite length in characters.
        let mut best: BinaryHeap<(i64, usize, String, u32, i64)> =
            BinaryHeap::with_capacity(PICKER_LIMIT);
        let mut folded = String::new();
        for (i, block) in self.letters.iter().enumerate() {
            let mut bits = if extend { self.eligible[i] } else { u64::MAX };
            for &letter in &letters {
                bits &= block[letter];
                if bits == 0 {
                    break;
                }
            }
            self.eligible[i] = 0;
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let n = i * 64 + bit;
                let Some(entry) = self.entries.get(n) else {
                    break;
                };
                let end = self
                    .entries
                    .get(n + 1)
                    .map_or(self.text.len(), |e| e.start as usize);
                let name = &self.text[entry.start as usize..end];
                if name.is_ascii() {
                    folded.clear();
                    folded.push_str(name);
                    folded.make_ascii_lowercase();
                } else {
                    folded = name.to_lowercase();
                }
                let folded = folded.as_str();
                if !symbol_search::matches(folded, term) {
                    continue;
                }
                self.eligible[i] |= 1 << bit;
                let Some(rank) = symbol_search::score(name, folded, query, term) else {
                    continue;
                };
                let candidate = (rank, name.chars().count(), folded, entry.source, entry.id);
                if best.len() == PICKER_LIMIT {
                    let (r, len, text, source, id) = best.peek().unwrap();
                    if candidate >= (*r, *len, text.as_str(), *source, *id) {
                        continue;
                    }
                    best.pop();
                }
                best.push((rank, candidate.1, folded.to_owned(), entry.source, entry.id));
            }
        }
        self.previous = term.to_owned();
        best.into_sorted_vec().into_iter().map(|v| v.4).collect()
    }
}

#[cfg(test)]
mod tests;
