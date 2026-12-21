mod document;
pub use document::Block;
use quickref_core::{Hit, Library, Source};
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub type References = std::collections::HashMap<usize, Vec<(std::ops::Range<usize>, Hit)>>;

fn references(db: &Library, from: &str, blocks: &[Block]) -> Result<References> {
    static NAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\b[\p{L}_]\w*(?:(?:\.|::)[\p{L}_]\w*)+\b").unwrap()
    });
    let mut resolved = std::collections::HashMap::new();
    let mut links = References::new();
    for (i, b) in blocks.iter().enumerate().filter(|(_, b)| {
        matches!(b.tag.as_str(), "pre" | "code" | "p" | "dt") && !b.html.contains("<img")
    }) {
        for token in NAME.find_iter(&b.text) {
            let name = token.as_str();
            if name.len() > 256 || (resolved.len() >= 4096 && !resolved.contains_key(name)) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(entry) = resolved.entry(name) {
                entry.insert(db.reference(from, name)?);
            }
            if let Some(hit) = &resolved[name] {
                links
                    .entry(i)
                    .or_default()
                    .push((token.range(), hit.clone()));
            }
        }
    }
    Ok(links)
}

pub struct Page {
    pub hit: Hit,
    pub references: std::rc::Rc<References>,
    pub source: Source,
    pub outline: Vec<Hit>,
    pub blocks: std::rc::Rc<[Block]>,
    pub target: usize,
    #[cfg(feature = "desktop")]
    pub scroll: gpui::ListState,
    pub attribution: String,
}

// Only consume the core's passive document, never the original files or external URLs.
fn page(db: &Library, hit: Hit) -> Result<Page> {
    let doc = db.document(&hit.id)?;
    let (blocks, target) = document::decode(&doc.url)?;
    #[cfg(feature = "desktop")]
    let scroll = {
        let handle =
            gpui::ListState::new(blocks.len() + 1, gpui::ListAlignment::Top, gpui::px(260.));
        handle.scroll_to(gpui::ListOffset {
            item_ix: target,
            offset_in_item: gpui::px(0.),
        });
        handle
    };
    Ok(Page {
        references: references(db, &hit.id, &blocks)?.into(),
        source: db.symbol_source(&hit.id)?,
        hit,
        outline: doc.outline,
        blocks: blocks.into(),
        target,
        #[cfg(feature = "desktop")]
        scroll,
        attribution: doc.attribution,
    })
}

pub struct Picker {
    pub scoped: bool,
    pub source: Option<Source>,
    pub query: String,
    pub results: Vec<Hit>,
    pub selected: usize,
    #[cfg(feature = "desktop")]
    pub scroll: gpui::ScrollHandle,
}

pub struct Session {
    db: Library,
    _profile: Option<tempfile::TempDir>,
    pub root: PathBuf,
    pub welcome: bool,
    pub sources: Vec<Source>,
    pub current: Page,
    pub picker: Option<Picker>,
    back: Vec<Page>,
    forward: Vec<Page>,
}

impl Session {
    pub fn offline_fixture(&self) -> bool {
        self._profile.is_some()
    }

    pub fn fixtures() -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let mut session = Self::load(profile.path().to_owned())?;
        session._profile = Some(profile);
        Ok(session)
    }

    pub fn desktop() -> Result<Self> {
        let root = match std::env::var_os("QUICKREF_GPUI_HOME") {
            Some(path) => PathBuf::from(path),
            None => std::env::home_dir()
                .ok_or("No home directory")?
                .join(".quickref-gpui"),
        };
        let mut session = Self::load(root)?;
        session.welcome = !session.root.join("onboarded").is_file();
        Ok(session)
    }

    pub fn finish_welcome(&mut self) -> Result<()> {
        std::fs::write(self.root.join("onboarded"), b"1")?;
        self.welcome = false;
        Ok(())
    }

    fn load(root: PathBuf) -> Result<Self> {
        let mut db = Library::open(&root)?;
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let installed = db.sources()?;
        for (slug, version, file) in [
            ("orbit", "1.2.0", "orbit.quickref"),
            ("survey", "2.4", "Survey.docset"),
        ] {
            if !installed
                .iter()
                .any(|s| s.id == slug && s.version == version)
            {
                db.import(&fixtures.join(file))?;
            }
        }
        let first = db
            .search_version("rotate", "orbit", "1.2.0")?
            .into_iter()
            .next()
            .ok_or("Missing rotate")?;
        let current = page(&db, first)?;
        let sources = db.sources()?;
        Ok(Self {
            db,
            _profile: None,
            sources,
            root,
            welcome: false,
            forward: vec![],
            current,
            picker: None,
            back: vec![],
        })
    }

    pub fn refresh(&mut self) -> Result<()> {
        self.sources = self.db.sources()?;
        let installed = |p: &Page| {
            self.sources
                .iter()
                .any(|s| s.id == p.source.id && s.version == p.source.version)
        };
        self.back.retain(installed);
        self.forward.retain(installed);
        if !installed(&self.current) {
            let sample = self
                .db
                .search_version("rotate", "orbit", "1.2.0")?
                .into_iter()
                .next()
                .ok_or("Missing sample")?;
            self.current = page(&self.db, sample)?;
        }
        if let Some(p) = &self.picker {
            self.search_in(p.source.clone(), p.query.clone())?;
        }
        Ok(())
    }

    pub fn search(&mut self, scoped: bool, query: String) -> Result<()> {
        self.search_in(scoped.then(|| self.current.source.clone()), query)
    }

    pub fn search_in(&mut self, source: Option<Source>, query: String) -> Result<()> {
        let results = match &source {
            Some(s) => self.db.search_version(&query, &s.id, &s.version)?,
            None => self.db.search(&query, None)?,
        };
        self.picker = Some(Picker {
            scoped: source.is_some(),
            source,
            query,
            results,
            selected: 0,
            #[cfg(feature = "desktop")]
            scroll: gpui::ScrollHandle::new(),
        });
        Ok(())
    }

    pub fn suggested_scope(&self) -> Option<&Source> {
        let picker = self.picker.as_ref().filter(|p| !p.scoped)?;
        let key = picker.query.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.sources
            .iter()
            .filter_map(|source| {
                let name = source.name.to_lowercase();
                let id = source.id.to_lowercase();
                let rank = if name == key || id == key {
                    0
                } else if name.split_whitespace().next() == Some(&key)
                    || id.rsplit([':', '/']).next() == Some(&key)
                {
                    1
                } else if name.starts_with(&key) {
                    2
                } else {
                    return None;
                };
                Some((
                    (
                        rank,
                        source.id != self.current.source.id
                            || source.version != self.current.source.version,
                    ),
                    source,
                ))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, s)| s)
    }

    pub fn cancel(&mut self) {
        self.picker = None;
    }

    pub fn commit(&mut self) -> Result<()> {
        let Some(hit) = self
            .picker
            .as_ref()
            .and_then(|p| p.results.get(p.selected))
            .cloned()
        else {
            return Ok(());
        };
        self.open(hit)
    }

    pub fn open(&mut self, hit: Hit) -> Result<()> {
        if hit.id != self.current.hit.id {
            let next = page(&self.db, hit)?;
            self.back.push(std::mem::replace(&mut self.current, next));
            self.forward.clear();
            if self.back.len() > 32 {
                self.back.remove(0);
            }
        }
        self.cancel();
        Ok(())
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn back(&mut self) {
        self.cancel();
        if let Some(prev) = self.back.pop() {
            self.forward
                .push(std::mem::replace(&mut self.current, prev));
        }
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn forward(&mut self) {
        self.cancel();
        if let Some(next) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.current, next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reopen_and_search_another_installation() -> Result<()> {
        let temp = tempfile::tempdir()?;
        drop(Session::load(temp.path().into())?);
        let mut session = Session::load(temp.path().into())?;
        assert_eq!(session.sources.len(), 2);
        let survey = session
            .sources
            .iter()
            .find(|s| s.id == "survey")
            .unwrap()
            .clone();
        session.search_in(Some(survey), "rotate".into())?;
        session.commit()?;
        assert_eq!(session.current.source.id, "survey");
        session.back();
        assert_eq!(session.current.source.id, "orbit");
        session.forward();
        assert_eq!(session.current.source.id, "survey");
        Ok(())
    }

    #[test]
    fn every_fixture_target_opens() -> Result<()> {
        let s = Session::fixtures()?;
        let results = s.db.search("", None)?;
        assert_eq!(results.len(), 6);
        for hit in results {
            let target = page(&s.db, hit)?;
            assert_eq!(target.blocks[target.target].text, target.hit.name);
        }
        Ok(())
    }

    #[test]
    fn scoped_cancel_commit_back() -> Result<()> {
        let mut s = Session::fixtures()?;
        let original = s.current.hit.id.clone();
        assert_eq!(s.current.blocks[s.current.target].text, "rotate");
        assert!(
            s.current
                .blocks
                .iter()
                .any(|b| b.html.contains("data:image/png;base64,"))
        );
        assert!(s.current.blocks.iter().any(|b| b.text == "rotateAxis"));
        s.search(true, "rotate".into())?;
        assert_eq!(
            s.picker
                .as_ref()
                .unwrap()
                .results
                .iter()
                .filter(|h| h.name == "rotate")
                .count(),
            1
        );
        s.cancel();
        assert_eq!(s.current.hit.id, original);
        assert!(s.back.is_empty());
        s.search(true, "rotateAxis".into())?;
        s.commit()?;
        assert_eq!(s.current.blocks[s.current.target].text, "rotateAxis");
        assert!(s.current.blocks.iter().any(|b| b.text.contains("UnitVec3")));
        s.back();
        assert_eq!(s.current.hit.id, original);
        Ok(())
    }
    #[test]
    fn global_named_anchor_and_empty_results() -> Result<()> {
        let mut s = Session::fixtures()?;
        s.search(false, "rotate".into())?;
        let p = s.picker.as_mut().unwrap();
        p.selected = p
            .results
            .iter()
            .position(|h| h.name == "rotate" && h.source != s.current.hit.source)
            .unwrap();
        s.commit()?;
        assert!(
            s.current.blocks[s.current.target + 1]
                .text
                .contains("true north")
        );
        assert!(
            !s.current
                .blocks
                .iter()
                .any(|b| b.html.contains("127.0.0.1") || b.tag == "img")
        );
        s.search(true, "rotateAxis".into())?;
        s.commit()?;
        assert!(s.picker.unwrap().results.is_empty());
        Ok(())
    }
}
