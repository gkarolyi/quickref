//! Installation-wide publisher tree, overlaid with the current document's anchored symbols.
use super::{DocumentLink, Hit, Library, LocalTarget, Page, Result, Session};
use std::{
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

#[cfg(any(test, feature = "ui-tests"))]
const CONTENTS: &str = "quickref-book.html";

#[derive(Default)]
pub(super) struct Books(HashMap<(String, String), Option<Rc<Contents>>>);

struct Contents {
    chapters: Vec<Chapter>,
    symbols: Cell<bool>,
    preferences: PathBuf,
    revision: Cell<u64>,
}

pub struct Chapter {
    id: String,
    pub title: String,
    pub depth: usize,
    pub parent: Option<usize>,
    target: Option<LocalTarget>,
    has_children: bool,
    // None follows the reader. An explicit collapse wins even as the article scrolls.
    manual: Cell<Option<bool>>,
    revealed: Cell<bool>,
}

impl Chapter {
    pub fn expanded(&self) -> bool {
        self.manual.get().unwrap_or(self.revealed.get())
    }
    pub fn group(&self) -> bool {
        self.target.is_none()
    }
}

pub struct Book {
    contents: Rc<Contents>,
    positions: Vec<(usize, bool, usize)>,
    // Indices into Page::outline, not copies of the hits or per-history copies of the tree.
    children: HashMap<usize, Vec<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Chapter(usize),
    Symbol(usize, Option<usize>),
}

impl Contents {
    fn load(db: &Library, hit: &Hit, root: &Path) -> Option<Rc<Self>> {
        let nodes = db.navigation(&hit.source_id, &hit.version).ok()?;
        if nodes.is_empty() {
            return None;
        }
        // Never use publisher-provided strings as file names.
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        (&hit.source_id, &hit.version).hash(&mut hash);
        let preferences = root.join(format!("navigation-{}.json", hash.finish()));
        let (symbols, mut manual): (bool, HashMap<String, bool>) = std::fs::read(&preferences)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut chapters: Vec<Chapter> = Vec::with_capacity(nodes.len());
        let mut indices = HashMap::new();
        for node in nodes {
            let parent = node.parent.and_then(|id| indices.get(&id).copied());
            let depth = parent.map_or(0, |i: usize| {
                chapters[i].has_children = true;
                chapters[i].depth + 1
            });
            let target = match node.target {
                None => None,
                Some(href) => match DocumentLink::parse("index.html", &href)? {
                    DocumentLink::Offline(target) => Some(target),
                    _ => return None,
                },
            };
            indices.insert(node.id.clone(), chapters.len());
            chapters.push(Chapter {
                manual: Cell::new(manual.remove(&node.id)),
                id: node.id,
                title: node.title,
                parent,
                depth,
                target,
                has_children: false,
                revealed: Cell::new(false),
            });
        }
        Some(Rc::new(Self {
            chapters,
            symbols: Cell::new(symbols),
            preferences,
            revision: Cell::new(0),
        }))
    }

    fn save(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
        let choices: HashMap<_, _> = self
            .chapters
            .iter()
            .filter_map(|c| Some((&c.id, c.manual.get()?)))
            .collect();
        if let Ok(bytes) = serde_json::to_vec(&(self.symbols.get(), choices))
            && let Err(e) = std::fs::write(&self.preferences, bytes)
        {
            eprintln!("Could not save navigation preferences: {e}");
        }
    }
}

impl Books {
    pub(super) fn retain_installed(&mut self, sources: &[quickref_core::Source]) {
        self.0.retain(|(id, version), _| {
            sources.iter().any(|s| &s.id == id && &s.version == version)
        });
    }

    pub(super) fn for_page(
        &mut self,
        db: &Library,
        page: &Page,
        root: &Path,
        fragment: Option<&str>,
        anchors: &HashMap<String, usize>,
    ) -> Option<Book> {
        let hit = &page.hit;
        let contents = self
            .0
            .entry((hit.source_id.clone(), hit.version.clone()))
            .or_insert_with(|| Contents::load(db, hit, root))
            .clone()?;
        let mut positions: Vec<_> = contents
            .chapters
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let target = c.target.as_ref()?;
                if target.path() != page.path {
                    return None;
                }
                let anchor = target.fragment();
                Some((
                    *anchors.get(anchor.unwrap_or_default())?,
                    anchor == fragment,
                    i,
                ))
            })
            .collect();
        positions.sort_unstable();
        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, block) in page.outline_blocks.iter().enumerate() {
            let Some(block) = block else { continue };
            let end = positions.partition_point(|(at, _, _)| at <= block);
            if let Some(&(at, _, parent)) = positions[..end].last()
                && at != *block
            {
                children.entry(parent).or_default().push(i);
            }
        }
        for group in children.values_mut() {
            group.sort_by_key(|&i| page.outline_blocks[i]);
        }
        Some(Book {
            contents,
            positions,
            children,
        })
    }
}

impl Book {
    pub fn chapter(&self, i: usize) -> &Chapter {
        &self.contents.chapters[i]
    }

    /// Changes whenever a user modifies the shared tree, including from history.
    pub fn revision(&self) -> u64 {
        self.contents.revision.get()
    }

    pub fn symbols(&self) -> bool {
        self.contents.symbols.get()
    }
    pub fn set_symbols(&self, value: bool) {
        self.contents.symbols.set(value);
        self.contents.save();
    }
    pub fn branch(&self, i: usize) -> bool {
        self.chapter(i).has_children || self.children.contains_key(&i)
    }
    pub fn toggle(&self, i: usize) {
        let c = self.chapter(i);
        c.manual.set(Some(!c.expanded()));
        self.contents.save();
    }
    pub fn collapse(&self) {
        for (i, c) in self.contents.chapters.iter().enumerate() {
            c.revealed.set(false);
            if self.branch(i) {
                c.manual.set(Some(false));
            }
        }
        self.contents.save();
    }
    pub fn active_chapter(&self, top: usize) -> Option<usize> {
        let end = self.positions.partition_point(|(at, _, _)| *at <= top);
        self.positions[..end].last().map(|&(_, _, i)| i)
    }
    pub fn reveal(&self, top: usize, force: bool) {
        let mut current = self.active_chapter(top);
        while let Some(i) = current {
            let c = self.chapter(i);
            if force {
                c.manual.set(None);
            }
            c.revealed.set(true);
            current = c.parent;
        }
        if force {
            self.contents.save();
        }
    }

    pub fn rows(&self, page: &Page, top: usize, query: &str) -> (Vec<Row>, Option<Row>) {
        let active = self.active_chapter(top);
        let mut selected = active.map(Row::Chapter);
        if let Some(i) = active
            && let Some(s) = page.active_row(top)
            && self
                .children
                .get(&i)
                .is_some_and(|items| items.contains(&s))
        {
            selected = Some(Row::Symbol(s, Some(i)));
        }
        let chapters = &self.contents.chapters;
        let filtering = !query.is_empty();
        let matches = |i: usize| !filtering || page.outline[i].name.to_lowercase().contains(query);
        let mut keep = vec![false; chapters.len()];
        if filtering {
            // Reverse preorder propagates each match exactly once, without changing disclosures.
            for (i, c) in chapters.iter().enumerate().rev() {
                keep[i] |= c.title.to_lowercase().contains(query)
                    || self
                        .children
                        .get(&i)
                        .is_some_and(|v| v.iter().copied().any(matches));
                if keep[i]
                    && let Some(p) = c.parent
                {
                    keep[p] = true;
                }
            }
        } else {
            self.reveal(top, false);
            let mut current = active;
            while let Some(i) = current {
                let c = self.chapter(i);
                if !c.expanded() {
                    selected = Some(Row::Chapter(i));
                }
                current = c.parent;
            }
        }
        let mut rows = vec![];
        let mut visible_depth = 0;
        for (i, c) in chapters.iter().enumerate() {
            if (filtering && !keep[i]) || (!filtering && c.depth > visible_depth) {
                continue;
            }
            rows.push(Row::Chapter(i));
            let open = filtering || c.expanded();
            visible_depth = c.depth + usize::from(open);
            if open && let Some(items) = self.children.get(&i) {
                rows.extend(
                    items
                        .iter()
                        .copied()
                        .filter(|&s| matches(s))
                        .map(|s| Row::Symbol(s, Some(i))),
                );
            }
        }
        (rows, selected)
    }
}

impl Session {
    pub fn open_chapter(&mut self, index: usize) -> Result<()> {
        let book = self
            .current
            .as_ref()
            .and_then(|p| p.book.as_ref())
            .ok_or("No book is open")?;
        let chapter = book.contents.chapters.get(index).ok_or("Unknown chapter")?;
        if let Some(target) = &chapter.target {
            self.follow_target(target.clone())
        } else {
            book.toggle(index);
            Ok(())
        }
    }
}

#[cfg(any(test, feature = "ui-tests"))]
impl Session {
    pub fn book_fixture() -> Result<Self> {
        use std::fs;
        let mut session = Self::empty_fixture()?;
        let dir = tempfile::tempdir()?;
        let pack = dir.path().join("graphs.quickref");
        let pages = pack.join("pages");
        fs::create_dir_all(pages.join("chapters"))?;
        fs::write(
            pack.join("symbols.json"),
            r#"[
            {"name":"Paths","kind":"Chapter","target":"chapters/paths.html"},
            {"name":"Walks","kind":"Section","target":"chapters/paths.html#walks"}
        ]"#,
        )?;
        fs::write(pages.join("index.html"), "<h1>Foundations</h1>")?;
        fs::write(
            pages.join("chapters/paths.html"),
            "<h1>Paths</h1><p>Introduction</p><h2 id='walks'>Walks</h2>",
        )?;
        fs::write(pages.join("trees.html"), "<h1>Trees</h1>")?;
        for version in ["1", "2"] {
            fs::write(
                pack.join("manifest.json"),
                format!(
                    r#"{{"format_version":1,"id":"graphs","name":"Graphs","version":"{version}","attribution":"Test"}}"#
                ),
            )?;
            if version == "2" {
                fs::write(
                    pages.join(CONTENTS),
                    "
                    <h1><a href='index.html'>I. Foundations</a></h1>
                    <h2><a href='chapters/paths.html'>1. Paths</a></h2>
                    <h3><a href='chapters/paths.html#%77alks'>1.1 Walks</a></h3>
                    <h2><a href='trees.html'>2. Trees</a></h2>
                    <h1><a href='https://example.org/'>External</a></h1>
                    <h1><a href='../unsafe.html'>Unsafe</a></h1>
                ",
                )?;
            }
            session.db.import(&pack)?;
        }
        session.refresh()?;
        let hit = session
            .db
            .browse("graphs", "2", 0)?
            .entries
            .into_iter()
            .find(|h| h.name == "Walks")
            .unwrap();
        session.open(hit)?;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires QUICKREF_HOME with a locally imported book and QUICKREF_BOOK_SYMBOL"]
    fn check_installed_book_destinations() -> Result<()> {
        let home = std::env::var_os("QUICKREF_HOME").ok_or("Missing test profile")?;
        let mut session = Session::desktop_at(std::path::PathBuf::from(home))?;
        let symbol = std::env::var("QUICKREF_BOOK_SYMBOL")?;
        let hit = session
            .db
            .symbol(symbol.parse()?)?
            .ok_or("Unknown book symbol")?;
        session.open(hit)?;
        let contents = session
            .current
            .as_ref()
            .unwrap()
            .book
            .as_ref()
            .ok_or("No book contents")?
            .contents
            .clone();
        let mut checked = 0;
        for (i, chapter) in contents.chapters.iter().enumerate() {
            let Some(target) = &chapter.target else {
                continue;
            };
            session.open_chapter(i)?;
            let page = session.current.as_ref().unwrap();
            assert_eq!(page.path, target.path(), "{}", chapter.title);
            let active = page.book.as_ref().unwrap().active_chapter(page.target);
            assert_eq!(active, Some(i), "{}", chapter.title);
            checked += 1;
            session.back();
        }
        assert!(checked > 0);
        println!("Checked {checked} offline destinations");
        Ok(())
    }

    #[test]
    fn metadata_groups_page_symbols_and_remembers_manual_choices() -> Result<()> {
        use Row::{Chapter as C, Symbol};
        use std::fs;
        let mut session = Session::empty_fixture()?;
        let pack = tempfile::tempdir()?;
        let root = pack.path();
        fs::create_dir(root.join("pages"))?;
        fs::write(
            root.join("manifest.json"),
            r#"{"format_version":1,"id":"api","name":"API","version":"1","attribution":"Test"}"#,
        )?;
        fs::write(
            root.join("symbols.json"),
            r#"[{"name":"Widget","kind":"Type","target":"widget.html"},{"name":"Widget.run","kind":"Method","target":"widget.html#run"}]"#,
        )?;
        fs::write(
            root.join("navigation.json"),
            r#"[{"id":"group","title":"UI"},{"id":"widget","parent":"group","title":"Widget","target":"widget.html"}]"#,
        )?;
        fs::write(
            root.join("pages/widget.html"),
            "<h1>Widget</h1><p id='run'>Run</p>",
        )?;
        session.db.import(root)?;
        session.refresh()?;
        session.open(session.db.search("Widget.run", None)?.remove(0))?;
        let page = session.current.as_ref().unwrap();
        let book = page.book.as_ref().unwrap();
        let method = Symbol(page.active_row(page.target).unwrap(), Some(1));
        let expected = (vec![C(0), C(1), method], Some(method));
        assert_eq!(book.rows(page, page.target, ""), expected);
        assert_eq!(book.rows(page, page.target, "run"), expected);
        book.set_symbols(true);
        session.open_chapter(0)?;
        assert!(!session.can_go_back());
        let reopened = Session::desktop_at(session.root.clone())?;
        let page = reopened.current.as_ref().unwrap();
        let book = page.book.as_ref().unwrap();
        assert!(book.symbols());
        assert_eq!(book.rows(page, page.target, ""), (vec![C(0)], Some(C(0))));
        Ok(())
    }

    #[test]
    fn ordered_book_tracks_sections_history_and_collapsed_ancestors() -> Result<()> {
        let mut session = Session::book_fixture()?;
        let page = session.current.as_ref().unwrap();
        let book = page.book.as_ref().unwrap();
        assert_eq!(page.outline.len(), 2);
        use Row::Chapter as C;
        let all = vec![C(0), C(1), C(2), C(3)];
        assert_eq!(book.rows(page, page.target, ""), (all.clone(), Some(C(2))));
        assert_eq!(book.chapter(2).title, "1.1 Walks");
        assert_eq!(book.chapter(2).depth, 2);
        book.toggle(0);
        assert_eq!(book.rows(page, page.target, ""), (vec![C(0)], Some(C(0))));
        assert_eq!(book.rows(page, 0, "walks").0, all[..3]);
        assert_eq!(book.rows(page, 0, ""), (vec![C(0)], Some(C(0))));
        book.reveal(0, true);
        assert_eq!(book.rows(page, 0, ""), (all, Some(C(1))));
        let contents = book.contents.clone();
        session.open_chapter(3)?;
        let trees = session.current.as_ref().unwrap();
        assert_eq!(trees.path, "trees.html");
        assert!(!trees.indexed);
        let book = trees.book.as_ref().unwrap();
        assert!(Rc::ptr_eq(&contents, &book.contents));
        assert_eq!(book.rows(trees, 0, "").1, Some(C(3)));
        session.open_chapter(2)?;
        assert_eq!(session.current.as_ref().unwrap().hit.name, "Walks");
        session.back();
        assert_eq!(session.current.as_ref().unwrap().path, "trees.html");
        session.forward();
        assert_eq!(session.current.as_ref().unwrap().target, 2);
        Ok(())
    }

    #[test]
    fn missing_contents_is_cached_per_version() -> Result<()> {
        let mut session = Session::book_fixture()?;
        for hit in session.db.browse("graphs", "1", 0)?.entries {
            session.open(hit)?;
            assert!(session.current.as_ref().unwrap().book.is_none());
        }
        assert_eq!(session.books.0.len(), 2);
        session.db.remove_version("graphs", "1")?;
        session.refresh()?;
        assert_eq!(session.books.0.len(), 1);
        assert!(session.current.as_ref().unwrap().book.is_some());
        Ok(())
    }
}
