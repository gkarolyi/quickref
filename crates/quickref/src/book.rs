//! The optional, installation-relative table of contents is shared by all pages of a book.
use super::{DocumentLink, Hit, Library, LocalTarget, Result, Session};
use scraper::{Html, Selector};
use std::{cell::Cell, collections::HashMap, rc::Rc};

const CONTENTS: &str = "quickref-book.html";

#[derive(Default)]
pub(super) struct Books(HashMap<(String, String), Option<Rc<Contents>>>);

#[derive(Default)]
struct Contents {
    chapters: Vec<Chapter>,
    active: Cell<Option<usize>>,
    #[cfg(feature = "desktop")]
    scroll: gpui::UniformListScrollHandle,
}

pub struct Chapter {
    pub title: String,
    pub depth: usize,
    pub has_children: bool,
    parent: Option<usize>,
    target: LocalTarget,
    expanded: Cell<bool>,
}

impl Chapter {
    pub fn expanded(&self) -> bool {
        self.expanded.get()
    }

    pub fn toggle(&self) {
        self.expanded.set(!self.expanded());
    }
}

pub struct Book {
    contents: Rc<Contents>,
    // Only this page's destinations, resolved against the same anchors as the article.
    positions: Vec<(usize, bool, usize)>,
}

impl Contents {
    fn load(db: &Library, hit: &Hit) -> Option<Rc<Self>> {
        let DocumentLink::Offline(target) = DocumentLink::parse(CONTENTS, CONTENTS)? else {
            return None;
        };
        let doc = db.document(&hit.id, Some(target)).ok()?;
        let html = Html::parse_document(&doc.html);
        let headings = Selector::parse("h1,h2,h3,h4,h5,h6").unwrap();
        let links = Selector::parse("a[href]").unwrap();
        let mut chapters: Vec<Chapter> = vec![];
        let mut parents: Vec<(u8, usize)> = vec![];
        for heading in html.select(&headings) {
            let level = heading.value().name().as_bytes()[1];
            while parents.last().is_some_and(|&(h, _)| h >= level) {
                parents.pop();
            }
            let Some(link) = heading.select(&links).next() else {
                continue;
            };
            let Some(DocumentLink::Offline(target)) =
                DocumentLink::parse(CONTENTS, link.attr("href")?)
            else {
                continue;
            };
            let title = link.text().collect::<String>();
            if title.trim().is_empty() || target.path() == CONTENTS {
                continue;
            }
            let parent = parents.last().map(|&(_, i)| i);
            if let Some(i) = parent {
                chapters[i].has_children = true;
            }
            let depth = parents.len();
            parents.push((level, chapters.len()));
            chapters.push(Chapter {
                title: title.trim().into(),
                depth,
                parent,
                target,
                has_children: false,
                expanded: Cell::new(false),
            });
        }
        (!chapters.is_empty()).then(|| {
            Rc::new(Self {
                chapters,
                ..Default::default()
            })
        })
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
        hit: &Hit,
        path: &str,
        fragment: Option<&str>,
        anchors: &HashMap<String, usize>,
    ) -> Option<Book> {
        let contents = self
            .0
            .entry((hit.source_id.clone(), hit.version.clone()))
            .or_insert_with(|| Contents::load(db, hit))
            .clone()?;
        let positions = contents
            .chapters
            .iter()
            .enumerate()
            .filter(|(_, c)| c.target.path() == path)
            .filter_map(|(i, c)| {
                let anchor = c.target.fragment();
                let block = *anchors.get(anchor.unwrap_or_default())?;
                Some((block, anchor == fragment, i))
            })
            .collect();
        Some(Book {
            contents,
            positions,
        })
    }
}

impl Book {
    pub fn chapter(&self, i: usize) -> &Chapter {
        &self.contents.chapters[i]
    }

    #[cfg(feature = "desktop")]
    pub fn scroll(&self) -> &gpui::UniformListScrollHandle {
        &self.contents.scroll
    }

    pub fn active_chapter(&self, top: usize) -> Option<usize> {
        self.positions
            .iter()
            .filter(|&&(block, _, _)| block <= top)
            .max()
            .map(|&(_, _, i)| i)
    }

    /// Reveal a newly reached destination, but let users collapse even the active branch.
    pub fn rows(&self, top: usize) -> (Vec<usize>, Option<usize>) {
        let mut selected = self.active_chapter(top);
        let changed = self.contents.active.replace(selected) != selected;
        let mut current = selected;
        while let Some(i) = current {
            let chapter = self.chapter(i);
            if changed {
                chapter.expanded.set(true);
            } else if !chapter.expanded() {
                selected = Some(i);
            }
            current = chapter.parent;
        }
        let mut rows = Vec::new();
        let mut visible_depth = 0;
        for (i, chapter) in self.contents.chapters.iter().enumerate() {
            if chapter.depth <= visible_depth {
                rows.push(i);
                visible_depth = chapter.depth + usize::from(chapter.expanded());
            }
        }
        #[cfg(feature = "desktop")]
        if changed && let Some(row) = rows.iter().position(|&i| Some(i) == selected) {
            self.scroll()
                .scroll_to_item(row, gpui::ScrollStrategy::Nearest);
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
        self.follow_target(chapter.target.clone())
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
        for (i, chapter) in contents.chapters.iter().enumerate() {
            session.open_chapter(i)?;
            let page = session.current.as_ref().unwrap();
            assert_eq!(page.path, chapter.target.path(), "{}", chapter.title);
            let active = page.book.as_ref().unwrap().active_chapter(page.target);
            assert_eq!(active, Some(i), "{}", chapter.title);
            session.back();
        }
        println!("Checked {} offline destinations", contents.chapters.len());
        Ok(())
    }

    #[test]
    fn ordered_book_tracks_sections_history_and_collapsed_ancestors() -> Result<()> {
        let mut session = Session::book_fixture()?;
        let page = session.current.as_ref().unwrap();
        let book = page.book.as_ref().unwrap();
        assert_eq!(page.outline.len(), 2);
        assert_eq!(book.rows(page.target), (vec![0, 1, 2, 3], Some(2)));
        assert_eq!(book.chapter(2).title, "1.1 Walks");
        assert_eq!(book.chapter(2).depth, 2);
        book.chapter(0).toggle();
        assert_eq!(book.rows(page.target), (vec![0], Some(0)));
        assert_eq!(book.rows(0), (vec![0, 1, 2, 3], Some(1)));
        let contents = book.contents.clone();
        session.open_chapter(3)?;
        let trees = session.current.as_ref().unwrap();
        assert_eq!(trees.path, "trees.html");
        assert!(!trees.indexed);
        let book = trees.book.as_ref().unwrap();
        assert!(Rc::ptr_eq(&contents, &book.contents));
        assert_eq!(book.rows(0).1, Some(3));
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
