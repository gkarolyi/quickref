mod document;
pub use document::Block;
use quickref_core::{Hit, Library};
use std::path::Path;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Page {
    pub hit: Hit,
    pub outline: Vec<Hit>,
    pub blocks: Vec<Block>,
    pub target: usize,
    #[cfg(feature = "desktop")]
    pub scroll: gpui::ScrollHandle,
    pub attribution: String,
}

// Only consume the core's passive document, never the original files or external URLs.
fn page(db: &Library, hit: Hit) -> Result<Page> {
    let doc = db.document(&hit.id)?;
    let (blocks, target) = document::decode(&doc.url)?;
    #[cfg(feature = "desktop")]
    let scroll = {
        let handle = gpui::ScrollHandle::new();
        handle.scroll_to_top_of_item(target);
        handle
    };
    Ok(Page {
        hit,
        outline: doc.outline,
        blocks,
        target,
        #[cfg(feature = "desktop")]
        scroll,
        attribution: doc.attribution,
    })
}

pub struct Picker {
    pub scoped: bool,
    pub query: String,
    pub results: Vec<Hit>,
    pub selected: usize,
}

pub struct Session {
    db: Library,
    _profile: tempfile::TempDir,
    pub current: Page,
    pub picker: Option<Picker>,
    back: Vec<Page>,
}

impl Session {
    pub fn fixtures() -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let mut db = Library::open(profile.path())?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        db.import(&root.join("orbit.quickref"))?;
        db.import(&root.join("Survey.docset"))?;
        let first = db
            .search("rotate", Some("orbit"))?
            .into_iter()
            .next()
            .ok_or("Missing rotate")?;
        let current = page(&db, first)?;
        Ok(Self {
            db,
            _profile: profile,
            current,
            picker: None,
            back: vec![],
        })
    }

    pub fn search(&mut self, scoped: bool, query: String) -> Result<()> {
        let here = &self.current.hit;
        let scope = scoped.then(|| here.source.to_lowercase());
        let mut results = self.db.search(&query, scope.as_deref())?;
        // The two fixture sources have distinct names and fewer than the core's 40-hit cap.
        if scoped {
            results.retain(|h| h.source == here.source && h.version == here.version);
        }
        self.picker = Some(Picker {
            scoped,
            query,
            results,
            selected: 0,
        });
        Ok(())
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
            self.current = prev;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
