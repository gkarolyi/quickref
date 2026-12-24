pub mod book;
mod document;
pub mod math;
mod quicklink;
pub use document::Block;
pub use quicklink::Quicklink;
use quickref_core::{DocumentLink, Hit, Library, LocalTarget, Source, SymbolMatch};
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone)]
pub enum Reference {
    Symbol(Hit),
    Url(String),
    Index(u32),
}
pub type References = std::collections::HashMap<usize, Vec<(std::ops::Range<usize>, Reference)>>;

fn references(db: &Library, from: &str, blocks: &[Block]) -> Result<References> {
    static NAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\b[\p{L}_]\w*(?:(?:\.|::)[\p{L}_]\w*)*\b").unwrap()
    });
    let mut resolved = std::collections::HashMap::new();
    let mut links = References::new();
    for (i, b) in blocks.iter().enumerate().filter(|(_, b)| {
        matches!(b.tag.as_str(), "pre" | "code" | "p" | "dt")
            && !b.html.contains("<img")
            && (matches!(b.tag.as_str(), "pre" | "code")
                || ![
                    "<strong", "<em", "<br", "<sub", "<sup", "<kbd", "<b>", "<i>",
                ]
                .iter()
                .any(|tag| b.html.contains(tag)))
    }) {
        let code = matches!(b.tag.as_str(), "pre" | "code");
        let mut row = b
            .links
            .iter()
            .map(|(range, url)| (range.clone(), Reference::Url(url.clone())))
            .collect::<Vec<_>>();
        for token in NAME.find_iter(&b.text) {
            let name = token.as_str();
            let inline = b.inline_code.partition_point(|r| r.end <= token.start());
            if !code
                && !name.contains(['.', ':'])
                && !b
                    .inline_code
                    .get(inline)
                    .is_some_and(|r| r.contains(&token.start()))
            {
                continue;
            }
            let next = b.links.partition_point(|(r, _)| r.end <= token.start());
            if b.links
                .get(next)
                .is_some_and(|(r, _)| r.start < token.end())
            {
                continue;
            }
            if name.len() > 256 || (resolved.len() >= 4096 && !resolved.contains_key(name)) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(entry) = resolved.entry(name) {
                let mut hit = db.reference(from, name)?;
                // Rust indexes often omit the module path (std::collections::HashMap::new).
                if hit.is_none()
                    && let Some((prefix, _)) = name.rsplit_once("::")
                    && let Some((module, _)) = prefix.rsplit_once("::")
                {
                    hit = db.reference(from, &name[module.len() + 2..])?;
                }
                entry.insert(hit);
            }
            if let Some(hit) = &resolved[name] {
                row.push((token.range(), Reference::Symbol(hit.clone())));
            }
        }
        if !row.is_empty() {
            row.sort_by_key(|(r, _)| r.start);
            links.insert(i, row);
        }
    }
    Ok(links)
}

pub struct Preview {
    pub title: String,
    pub source: String,
    pub source_id: String,
    pub snippets: Vec<Snippet>,
}

pub enum Snippet {
    Code(String, Option<String>),
    Prose(String, Vec<std::ops::Range<usize>>),
}

fn excerpt(hit: &Hit, blocks: &[Block], start: usize) -> Preview {
    let title = format!(
        "{} · {} · {} {}",
        hit.name, hit.kind, hit.source, hit.version
    );
    let mut bytes = title.len();
    let mut snippets = Vec::new();
    for (offset, b) in blocks.iter().skip(start).take(4).enumerate() {
        if offset > 0 && matches!(b.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            break;
        }
        if b.text == hit.name || b.text.trim().is_empty() {
            continue;
        }
        let trimmed = b.text.trim();
        let text: String = trimmed.chars().take(180).collect();
        bytes += 1 + text.len();
        snippets.push(if matches!(b.tag.as_str(), "pre" | "code") {
            Snippet::Code(text, b.language.clone())
        } else {
            // Inline ranges refer to the untrimmed block, in UTF-8 bytes.
            let offset = b.text.len() - b.text.trim_start().len();
            let inline = b
                .inline_code
                .iter()
                .filter_map(|r| {
                    let start = r.start.saturating_sub(offset);
                    let end = r.end.saturating_sub(offset).min(text.len());
                    (start < end).then_some(start..end)
                })
                .collect();
            Snippet::Prose(text, inline)
        });
        if b.tag == "p" || bytes > 240 {
            break;
        }
    }
    Preview {
        title,
        source: hit.source.clone(),
        source_id: hit.source_id.clone(),
        snippets,
    }
}

pub struct Page {
    pub hit: Hit,
    pub indexed: bool,
    path: String,
    destination: Option<LocalTarget>,
    pub references: std::rc::Rc<References>,
    pub source: Source,
    pub book: Option<book::Book>,
    pub outline: Vec<Hit>,
    pub outline_blocks: Vec<Option<usize>>,
    pub section_outline: bool,
    pub blocks: std::rc::Rc<[Block]>,
    pub target: usize,
    #[cfg(feature = "desktop")]
    pub scroll: gpui::ListState,
    pub attribution: String,
}

impl Page {
    fn use_sections(&mut self) {
        self.section_outline = true;
        self.outline.clear();
        self.outline_blocks.clear();
        for (i, block) in self.blocks.iter().enumerate() {
            if matches!(block.tag.as_str(), "h1" | "h2" | "h3") {
                self.outline.push(Hit {
                    name: block.text.clone(),
                    kind: "Section".into(),
                    ..self.hit.clone()
                });
                self.outline_blocks.push(Some(i));
            }
        }
    }

    pub fn active_row(&self, top: usize) -> Option<usize> {
        self.outline_blocks
            .iter()
            .enumerate()
            .filter_map(|(i, block)| {
                let block = (*block)?;
                (block <= top).then_some((block, self.outline[i].id == self.hit.id, i))
            })
            .max()
            .map(|(_, _, i)| i)
    }
}

fn index_page(session: &mut Session, source: &Source, number: u32) -> Result<Page> {
    let db = &session.db;
    let entries = db.browse(&source.id, &source.version, number)?;
    let mut hit = entries.entries.first().ok_or("Empty docset index")?.clone();
    hit.name = source.name.clone();
    hit.kind = "Index".into();
    let mut blocks = Vec::new();
    let mut references = References::new();
    // Keep imported names as plain text, never generated HTML or URLs.
    let mut append = |tag: &str, text: String, link: Option<Reference>| {
        if let Some(link) = link {
            references.insert(blocks.len(), vec![(0..text.len(), link)]);
        }
        blocks.push(Block {
            tag: tag.into(),
            text,
            html: String::new(),
            has_links: false,
            links: vec![],
            inline_code: vec![],
            language: None,
        });
    };
    append("h1", "Symbol index".into(), None);
    if number > 0 {
        append(
            "text",
            "← Previous page".into(),
            Some(Reference::Index(number - 1)),
        );
    }
    let mut initial = String::new();
    for item in entries.entries {
        let letter = item
            .name
            .chars()
            .next()
            .unwrap_or('#')
            .to_uppercase()
            .to_string();
        if initial != letter {
            initial = letter;
            append("h2", initial.clone(), None);
        }
        append("text", item.name.clone(), Some(Reference::Symbol(item)));
    }
    if entries.has_more {
        append(
            "text",
            "Next page →".into(),
            Some(Reference::Index(number + 1)),
        );
    }
    let mut page = Page {
        book: None,
        hit,
        indexed: false,
        path: String::new(),
        destination: Some(LocalTarget::symbol_index(number)),
        source: source.clone(),
        attribution: source.attribution.clone(),
        references: references.into(),
        outline: vec![],
        outline_blocks: vec![],
        section_outline: true,
        target: 0,
        #[cfg(feature = "desktop")]
        scroll: gpui::ListState::new(blocks.len() + 1, gpui::ListAlignment::Top, gpui::px(260.)),
        blocks: blocks.into(),
    };
    page.use_sections();
    page.book = session
        .books
        .for_page(db, &page, &session.root, None, &Default::default());
    Ok(page)
}

fn page(session: &mut Session, origin: Hit, destination: Option<LocalTarget>) -> Result<Page> {
    let db = &session.db;
    if let Some(number) = destination.as_ref().and_then(LocalTarget::index_number) {
        let source = db.symbol_source(&origin.id)?;
        return index_page(session, &source, number);
    }
    let doc = db.document(&origin.id, destination.clone())?;
    let indexed = doc.linked_symbol.is_some();
    let hit = doc.linked_symbol.unwrap_or(origin);
    let mut anchors = std::collections::HashMap::new();
    let (blocks, target) = document::parse_indexed(
        &doc.html,
        doc.fragment.as_deref().unwrap_or_default(),
        &mut anchors,
    )?;
    let outline_blocks = doc
        .outline_fragments
        .iter()
        .map(|key| anchors.get(key.as_deref().unwrap_or_default()).copied())
        .collect();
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
    let mut page = Page {
        references: references(db, &hit.id, &blocks)?.into(),
        source: db.symbol_source(&hit.id)?,
        book: None,
        hit,
        indexed,
        path: doc.path,
        destination,
        outline: doc.outline,
        outline_blocks,
        section_outline: false,
        blocks: blocks.into(),
        target,
        #[cfg(feature = "desktop")]
        scroll,
        attribution: doc.attribution,
    };
    if matches!(page.path.as_str(), "index.html" | "index.htm")
        && page.outline.len() <= 1
        && page.blocks.iter().any(|b| b.tag == "h2")
    {
        page.use_sections();
    }
    page.book = session
        .books
        .for_page(db, &page, &session.root, doc.fragment.as_deref(), &anchors);
    Ok(page)
}

pub struct Picker {
    /// Dropping the picker cancels delivery of stale search results.
    #[cfg(feature = "desktop")]
    pub lookup: Option<gpui::Task<()>>,
    pub commit_pending: bool,
    pub choices: Option<Vec<Source>>,
    pub scoped: bool,
    pub source: Option<Source>,
    pub query: String,
    pub results: Vec<SymbolMatch>,
    pub recent_count: usize,
    pub selected: usize,
    #[cfg(feature = "desktop")]
    pub scroll: gpui::ScrollHandle,
}

impl Picker {
    pub fn move_down(&mut self) {
        #[cfg(feature = "desktop")]
        if self.lookup.is_some() {
            self.selected = self.selected.saturating_add(1);
            return;
        }
        let len = self.choices.as_ref().map_or(self.results.len(), Vec::len);
        self.selected = (self.selected + 1).min(len.saturating_sub(1));
    }
}

pub struct Session {
    db: Library,
    books: book::Books,
    _profile: Option<tempfile::TempDir>,
    pub root: PathBuf,
    pub welcome: bool,
    pub sources: Vec<Source>,
    pub current: Option<Page>,
    pub picker: Option<Picker>,
    /// Consumed by the reader after drawing startup or refreshed installations.
    #[cfg(feature = "desktop")]
    pub picker_warm_pending: bool,
    preferred_scope: Option<Source>,
    back: Vec<Page>,
    forward: Vec<Page>,
}

impl Session {
    pub fn offline_fixture(&self) -> bool {
        self._profile.is_some()
    }

    pub fn empty_fixture() -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let mut session = Self::load(profile.path().to_owned())?;
        session._profile = Some(profile);
        Ok(session)
    }

    pub fn fixtures() -> Result<Self> {
        Self::fixture_library(&["orbit.quickref", "Survey.docset"], "rotate")
    }

    pub fn reference_fixture() -> Result<Self> {
        Self::fixture_library(
            &["rust.quickref", "orbit.quickref", "Survey.docset"],
            "HashMap::entry",
        )
    }

    fn fixture_library(files: &[&str], initial: &str) -> Result<Self> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let mut session = Self::empty_fixture()?;
        for file in files {
            session.db.import(&fixtures.join(file))?;
        }
        session.refresh()?;
        session.search(false, initial.into())?;
        session.commit()?;
        Ok(session)
    }

    pub fn desktop() -> Result<Self> {
        Self::desktop_at(quickref_core::profile_dir()?)
    }

    fn desktop_at(root: PathBuf) -> Result<Self> {
        let mut session = Self::load(root)?;
        // A CLI install may precede the first launch of the desktop app.
        session.welcome = session.sources.is_empty() && !session.root.join("onboarded").is_file();
        if !session.welcome {
            session.resume()?;
        }
        Ok(session)
    }

    fn resume(&mut self) -> Result<()> {
        if self.sources.is_empty() {
            return Ok(());
        }
        // Missing or unreadable content should never prevent opening the library.
        self.current = self
            .db
            .last_page()?
            .and_then(|(hit, destination)| page(self, hit, destination).ok());
        #[cfg(feature = "desktop")]
        if let Some(p) = &self.current
            && let Ok(Some((item_ix, offset))) = self.db.last_offset()
            && item_ix <= p.blocks.len()
            && offset.is_finite()
            && offset >= 0.
        {
            p.scroll.scroll_to(gpui::ListOffset {
                item_ix,
                offset_in_item: gpui::px(offset),
            });
        }
        self.search(false, String::new())
    }

    fn save_current(&self) {
        if let Some(p) = &self.current
            && let Err(error) = self.db.remember_page(&p.hit.id, p.destination.as_ref())
        {
            eprintln!("Could not save reading position: {error}");
        }
        #[cfg(feature = "desktop")]
        self.save_offset();
    }

    #[cfg(feature = "desktop")]
    pub fn save_offset(&self) {
        if let Some(p) = &self.current {
            let pos = p.scroll.logical_scroll_top();
            if let Err(e) = self
                .db
                .remember_offset(pos.item_ix, pos.offset_in_item.into())
            {
                eprintln!("Could not save scroll offset: {e}");
            }
        }
    }

    pub fn finish_welcome(&mut self) -> Result<()> {
        std::fs::write(self.root.join("onboarded"), b"1")?;
        self.welcome = false;
        Ok(())
    }

    fn load(root: PathBuf) -> Result<Self> {
        let db = Library::open(&root)?;
        let sources = db.sources()?;
        let preferred_scope = db.picker_scope()?;
        Ok(Self {
            db,
            _profile: None,
            books: Default::default(),
            sources,
            root,
            welcome: false,
            forward: vec![],
            current: None,
            picker: None,
            #[cfg(feature = "desktop")]
            picker_warm_pending: true,
            preferred_scope,
            back: vec![],
        })
    }

    /// Pick up CLI installs on activation without resetting an unchanged picker.
    pub fn refresh_installs(&mut self) -> Result<bool> {
        let sources = self.db.sources()?;
        if sources.len() == self.sources.len()
            && sources
                .iter()
                .zip(&self.sources)
                .all(|(a, b)| a.id == b.id && a.version == b.version)
        {
            return Ok(false);
        }
        self.refresh()?;
        Ok(true)
    }

    pub fn refresh(&mut self) -> Result<()> {
        self.sources = self.db.sources()?;
        self.books.retain_installed(&self.sources);
        #[cfg(feature = "desktop")]
        {
            self.picker_warm_pending = true;
        }
        self.preferred_scope = self.db.picker_scope()?;
        let installed = |p: &Page| {
            self.sources
                .iter()
                .any(|s| s.id == p.source.id && s.version == p.source.version)
        };
        self.back.retain(installed);
        self.forward.retain(installed);
        if self.current.as_ref().is_some_and(|p| !installed(p)) {
            self.current = self.back.pop().or_else(|| self.forward.pop());
            self.save_current();
        }
        if let Some(p) = &self.picker {
            if p.choices.is_some() {
                self.choose_scope(p.query.clone());
                return Ok(());
            }
            let source = p.source.clone().filter(|source| {
                self.sources
                    .iter()
                    .any(|s| s.id == source.id && s.version == source.version)
            });
            self.search_in(source, p.query.clone())?;
        }
        Ok(())
    }

    pub fn search(&mut self, scoped: bool, query: String) -> Result<()> {
        let source = if scoped {
            self.current
                .as_ref()
                .map(|p| p.source.clone())
                .or_else(|| self.preferred_scope.clone())
        } else {
            None
        };
        self.search_in(source, query)
    }

    pub fn search_in(&mut self, source: Option<Source>, query: String) -> Result<()> {
        let mut results = if query.trim().is_empty() {
            self.db.picker_recents(source.as_ref())?
        } else {
            vec![]
        };
        let recent_count = results.len();
        for m in self.db.search_picker(&query, source.as_ref())? {
            if !results[..recent_count].iter().any(|r| r.hit.id == m.hit.id) {
                results.push(m);
            }
        }
        if let Some(source) = &source
            && self
                .preferred_scope
                .as_ref()
                .is_none_or(|s| s.id != source.id || s.version != source.version)
        {
            self.db.remember_picker_scope(source)?;
            self.preferred_scope = Some(source.clone());
        }
        self.set_picker(source, query, results, recent_count);
        Ok(())
    }

    fn set_picker(
        &mut self,
        source: Option<Source>,
        query: String,
        results: Vec<SymbolMatch>,
        recent_count: usize,
    ) {
        self.picker = Some(Picker {
            #[cfg(feature = "desktop")]
            lookup: None,
            commit_pending: false,
            choices: None,
            scoped: source.is_some(),
            source,
            query,
            results,
            recent_count,
            selected: 0,
            #[cfg(feature = "desktop")]
            scroll: gpui::ScrollHandle::new(),
        });
    }

    pub fn choose_scope(&mut self, query: String) {
        let choices = self.matching_sources(&query).into_iter().cloned().collect();
        self.picker = Some(Picker {
            #[cfg(feature = "desktop")]
            lookup: None,
            commit_pending: false,
            choices: Some(choices),
            scoped: false,
            source: None,
            query,
            results: vec![],
            recent_count: 0,
            selected: 0,
            #[cfg(feature = "desktop")]
            scroll: gpui::ScrollHandle::new(),
        });
    }

    pub fn suggested_scopes(&self) -> Vec<&Source> {
        let Some(p) = self
            .picker
            .as_ref()
            .filter(|p| !p.scoped && p.choices.is_none() && !p.query.trim().is_empty())
        else {
            return vec![];
        };
        self.matching_sources(&p.query)
    }

    fn matching_sources(&self, query: &str) -> Vec<&Source> {
        let key = query.trim().to_lowercase();
        let mut matches: Vec<_> = self
            .sources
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
                } else if format!("{name} {}", source.version.to_lowercase()).starts_with(&key)
                    || id.starts_with(&key)
                {
                    2
                } else {
                    return None;
                };
                Some((
                    (
                        rank,
                        self.current.as_ref().is_none_or(|p| {
                            source.id != p.source.id || source.version != p.source.version
                        }),
                        self.preferred_scope
                            .as_ref()
                            .is_none_or(|s| source.id != s.id || source.version != s.version),
                    ),
                    source,
                ))
            })
            .collect();
        matches.sort_by_key(|(rank, _)| *rank);
        matches.into_iter().map(|(_, s)| s).collect()
    }

    pub fn cancel(&mut self) {
        self.picker = None;
    }

    pub fn commit(&mut self) -> Result<()> {
        if let Some(p) = &self.picker
            && let Some(choices) = &p.choices
        {
            if let Some(source) = choices.get(p.selected) {
                self.search_in(Some(source.clone()), String::new())?;
            }
            return Ok(());
        }
        let Some(hit) = self
            .picker
            .as_ref()
            .and_then(|p| p.results.get(p.selected))
            .map(|m| m.hit.clone())
        else {
            return Ok(());
        };
        self.open(hit)
    }

    pub fn open(&mut self, hit: Hit) -> Result<()> {
        if self
            .current
            .as_ref()
            .is_none_or(|p| !p.indexed || p.hit.id != hit.id)
        {
            let next = page(self, hit, None)?;
            self.db.remember_picker_symbol(&next.hit.id)?;
            self.set_page(next);
        } else {
            self.db.remember_picker_symbol(&hit.id)?;
        }
        self.cancel();
        Ok(())
    }

    pub fn open_home(&mut self, source: &Source) -> Result<()> {
        let first = self
            .db
            .browse(&source.id, &source.version, 0)?
            .entries
            .into_iter()
            .next()
            .ok_or("Empty docset")?;
        for path in ["index.html", "index.htm"] {
            let Some(DocumentLink::Offline(target)) = DocumentLink::parse("index.html", path)
            else {
                continue;
            };
            if let Ok(home) = page(self, first.clone(), Some(target)) {
                self.set_page(home);
                self.cancel();
                return Ok(());
            }
        }
        self.show_index(source, 0)
    }

    fn show_index(&mut self, source: &Source, number: u32) -> Result<()> {
        let home = index_page(self, source, number)?;
        self.set_page(home);
        self.cancel();
        Ok(())
    }

    pub fn turn_index(&mut self, number: u32) -> Result<()> {
        let source = self.current.as_ref().ok_or("No document")?.source.clone();
        self.show_index(&source, number)
    }

    /// Resolve only on hover. Never visit external URLs or update recents/history.
    pub fn preview(&self, reference: &Reference) -> Option<Preview> {
        let current = self.current.as_ref()?;
        let (id, target) = match reference {
            Reference::Index(_) => return None,
            Reference::Symbol(hit) => {
                if !current.section_outline
                    && let Some(index) = current.outline.iter().position(|h| h.id == hit.id)
                    && let Some(block) = current.outline_blocks.get(index).copied().flatten()
                {
                    return Some(excerpt(hit, &current.blocks, block));
                }
                (&hit.id, None)
            }
            Reference::Url(url) => match DocumentLink::parse(&current.path, url)? {
                DocumentLink::Offline(target) => (&current.hit.id, Some(target)),
                DocumentLink::External(url) => {
                    return Some(Preview {
                        title: format!(
                            "↗ Opens in browser · {}",
                            url.origin().ascii_serialization()
                        ),
                        source: String::new(),
                        source_id: String::new(),
                        snippets: Vec::new(),
                    });
                }
            },
        };
        let doc = self.db.document(id, target).ok()?;
        let hit = doc.linked_symbol?;
        let (blocks, start) = document::parse_indexed(
            &doc.html,
            doc.fragment.as_deref().unwrap_or_default(),
            &mut Default::default(),
        )
        .ok()?;
        Some(excerpt(&hit, &blocks, start))
    }

    /// Returns a validated browser destination, or navigates within the offline library.
    pub fn follow_link(&mut self, href: &str) -> Result<Option<String>> {
        let current = self.current.as_ref().ok_or("No document is open")?;
        match DocumentLink::parse(&current.path, href).ok_or("Unsupported documentation link")? {
            DocumentLink::External(url) => Ok(Some(url.into())),
            DocumentLink::Offline(target) => {
                self.follow_target(target)?;
                Ok(None)
            }
        }
    }

    fn follow_target(&mut self, target: LocalTarget) -> Result<()> {
        let current = self.current.as_ref().ok_or("No document is open")?;
        let hit = current.hit.clone();
        let next = page(self, hit, Some(target))?;
        if next.indexed {
            self.db.remember_picker_symbol(&next.hit.id)?;
        }
        self.set_page(next);
        self.cancel();
        Ok(())
    }

    fn set_page(&mut self, next: Page) {
        if let Some(prev) = self.current.replace(next) {
            self.back.push(prev);
        }
        self.save_current();
        self.forward.clear();
        if self.back.len() > 32 {
            self.back.remove(0);
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn back(&mut self) {
        self.cancel();
        if let Some(prev) = self.back.pop() {
            self.forward.extend(self.current.replace(prev));
            self.save_current();
        }
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn forward(&mut self) {
        self.cancel();
        if let Some(next) = self.forward.pop() {
            self.back.extend(self.current.replace(next));
            self.save_current();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn externally_installed_docs_are_available_on_first_launch() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let mut session = Session::desktop_at(root.into())?;
        assert!(session.welcome);
        Library::open(root)?
            .import(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/orbit.quickref"))?;
        assert!(session.refresh_installs()?);
        assert_eq!(session.sources.len(), 1);
        assert!(!session.refresh_installs()?);
        let reopened = Session::desktop_at(root.into())?;
        assert!(!reopened.welcome);
        assert!(reopened.picker.is_some());
        Ok(())
    }

    #[test]
    fn empty_and_legacy_samples_stay_removed_on_reopen() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut session = Session::load(temp.path().into())?;
        assert!(session.sources.is_empty());
        session.search(true, "rotate".into())?;
        assert!(session.picker.as_ref().unwrap().results.is_empty());
        session.commit()?;
        assert!(session.current.is_none());
        session
            .db
            .import(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/orbit.quickref"))?;
        drop(session);
        let mut session = Session::load(temp.path().into())?;
        assert_eq!(session.sources.len(), 1);
        session.search(false, "rotate".into())?;
        session.commit()?;
        assert!(session.current.is_some());
        session.db.remove_version("orbit", "1.2.0")?;
        session.refresh()?;
        assert!(session.current.is_none());
        assert!(Session::load(temp.path().into())?.sources.is_empty());
        Ok(())
    }

    #[test]
    fn every_fixture_target_opens() -> Result<()> {
        let mut s = Session::fixtures()?;
        let results = s.db.search("", None)?;
        assert_eq!(results.len(), 6);
        for hit in results {
            let target = page(&mut s, hit, None)?;
            assert_eq!(target.blocks[target.target].text, target.hit.name);
        }
        Ok(())
    }

    #[test]
    fn picker_recents_and_scope_survive_reopen_and_drop_removed_symbols() -> Result<()> {
        let mut s = Session::fixtures()?;
        let original = s.current.as_ref().unwrap().hit.id.clone();
        s.search(true, "axis".into())?;
        s.commit()?;
        let axis = s.current.as_ref().unwrap().hit.id.clone();
        let survey = s.sources.iter().find(|s| s.id == "survey").unwrap().clone();
        s.search_in(Some(survey), "bear".into())?;
        s.cancel(); // Merely selecting a candidate never records it as recent.

        let mut reopened = Session::load(s.root.clone())?;
        reopened.search(true, String::new())?;
        let picker = reopened.picker.as_ref().unwrap();
        assert_eq!(picker.source.as_ref().unwrap().id, "survey");
        assert_eq!(picker.recent_count, 0);
        reopened.search(false, String::new())?;
        let picker = reopened.picker.as_ref().unwrap();
        assert_eq!(picker.recent_count, 2);
        assert_eq!(picker.results[0].hit.id, axis);
        assert_eq!(picker.results[1].hit.id, original);
        assert_eq!(
            picker.results.iter().filter(|m| m.hit.id == axis).count(),
            1
        );
        reopened.search(false, "rotate".into())?;
        let picker = reopened.picker.as_ref().unwrap();
        assert_eq!(picker.recent_count, 0);
        assert_eq!(picker.results[0].hit.name, "rotate");

        reopened.db.remove_version("survey", "2.4")?;
        reopened.db.remove_version("orbit", "1.2.0")?;
        reopened.refresh()?;
        reopened.search(true, String::new())?;
        let picker = reopened.picker.unwrap();
        assert!(picker.source.is_none());
        assert!(picker.results.is_empty());
        assert_eq!(picker.recent_count, 0);
        Ok(())
    }

    #[test]
    #[cfg(feature = "desktop")]
    fn exact_offset_and_section_survive_reopen() -> Result<()> {
        let mut s = Session::fixture_library(&["fidelity.quickref"], "bytes.Clone")?;
        let p = s.current.as_ref().unwrap();
        let block = p.outline_blocks[3].unwrap() + 1;
        p.scroll.scroll_to(gpui::ListOffset {
            item_ix: block,
            offset_in_item: gpui::px(13.5),
        });
        s.save_offset();
        let mut reopened = Session::load(s.root.clone())?;
        reopened.resume()?;
        let page = reopened.current.unwrap();
        let pos = page.scroll.logical_scroll_top();
        assert_eq!(pos.offset_in_item, gpui::px(13.5));
        assert_eq!(page.active_row(pos.item_ix), Some(3));
        s.follow_link("#map")?;
        assert_eq!(s.db.last_offset()?.unwrap().1, 0.);
        Ok(())
    }

    #[test]
    fn resume_restores_history_destination_and_global_picker() -> Result<()> {
        let mut s = Session::reference_fixture()?;
        s.follow_link("entry.html#or_insert_with")?;
        s.back();
        let mut reopened = Session::load(s.root.clone())?;
        reopened.resume()?;
        assert_eq!(reopened.current.unwrap().hit.name, "HashMap::entry");
        assert!(!reopened.picker.unwrap().scoped);
        s.forward();
        s.follow_link("entry.html")?;
        let mut reopened = Session::load(s.root.clone())?;
        reopened.resume()?;
        let restored = reopened.current.unwrap();
        assert_eq!(restored.path, "entry.html");
        assert_eq!(restored.target, s.current.as_ref().unwrap().target);
        let source = &s.current.unwrap().source;
        s.db.remove_version(&source.id, &source.version)?;
        assert!(s.db.last_page()?.is_none());
        Ok(())
    }

    #[test]
    fn home_opens_real_index_or_browsable_fallback() -> Result<()> {
        let mut s =
            Session::fixture_library(&["fidelity.quickref", "rust.quickref"], "bytes.Clone")?;
        let real = s.current.as_ref().unwrap().source.clone();
        s.open_home(&real)?;
        assert_eq!(s.current.as_ref().unwrap().path, "index.html");
        s.follow_link("examples.html#map")?;
        assert_eq!(s.current.as_ref().unwrap().hit.name, "Array.map");
        let rust = s
            .sources
            .iter()
            .find(|v| v.id == "rust-collections")
            .unwrap()
            .clone();
        s.open_home(&rust)?;
        let home = s.current.as_ref().unwrap();
        assert!(home.section_outline && !home.indexed && s.picker.is_none());
        let Reference::Symbol(first) = home.references[&2][0].1.clone() else {
            panic!()
        };
        s.open(first.clone())?;
        assert_eq!(s.current.as_ref().unwrap().hit.id, first.id);
        s.back();
        let mut reopened = Session::load(s.root.clone())?;
        reopened.resume()?;
        assert_eq!(reopened.current.unwrap().blocks[0].text, "Symbol index");
        s.back();
        assert_eq!(s.current.unwrap().hit.name, "Array.map");
        Ok(())
    }

    #[test]
    fn generated_index_pages_stay_in_selected_version() -> Result<()> {
        let mut s = Session::empty_fixture()?;
        let dir = tempfile::tempdir()?;
        let pack = dir.path().join("browse.quickref");
        std::fs::create_dir_all(pack.join("pages"))?;
        let symbols = (0..51)
            .map(|i| {
                format!(
                    r#"{{"name":"item{i:02}","kind":"Function","target":"items.html#item{i:02}"}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        std::fs::write(pack.join("symbols.json"), format!("[{symbols}]"))?;
        for version in ["1", "2"] {
            std::fs::write(
                pack.join("manifest.json"),
                format!(
                    r#"{{"format_version":1,"id":"browse","name":"Browse","version":"{version}","attribution":"Test"}}"#
                ),
            )?;
            let html = (0..51)
                .map(|i| format!("<h2 id='item{i:02}'>Version {version} item{i:02}</h2>"))
                .collect::<String>();
            std::fs::write(pack.join("pages/items.html"), html)?;
            s.db.import(&pack)?;
        }
        s.refresh()?;
        let source = s.sources[1].clone();
        s.open_home(&source)?;
        let home = s.current.as_ref().unwrap();
        assert!(matches!(
            home.references[&(home.blocks.len() - 1)][0].1,
            Reference::Index(1)
        ));
        s.turn_index(1)?;
        let page = s.current.as_ref().unwrap();
        assert!(matches!(page.references[&1][0].1, Reference::Index(0)));
        let Reference::Symbol(last) = page.references[&3][0].1.clone() else {
            panic!()
        };
        s.open(last)?;
        let page = s.current.as_ref().unwrap();
        assert_eq!(page.blocks[page.target].text, "Version 2 item50");
        s.back();
        assert_eq!(s.current.unwrap().blocks[3].text, "item50");
        Ok(())
    }

    #[test]
    fn documentation_fidelity() -> Result<()> {
        let mut s = Session::fixture_library(&["fidelity.quickref"], "bytes.Clone")?;
        for (fragment, title, next) in [
            ("Clone", "Go · bytes.Clone", "func Clone(b []byte) []byte"),
            (
                "dict.get",
                "dict.get(key, default=None)",
                "Return the default for an absent key.",
            ),
            ("map", "MDN · Array.map", "items.map(x => x + 1)"),
            (
                "select",
                "PostgreSQL · SELECT",
                "ClausePurposeWHEREFilter rows before groupingHAVINGFilter groups",
            ),
            (
                "base",
                "Rails · ActiveRecord::Base",
                "Compare SELECT with dict.get.",
            ),
        ] {
            s.follow_link(&format!("#{fragment}"))?;
            let p = s.current.as_ref().unwrap();
            assert_eq!(p.blocks[p.target].text, title);
            let body = &p.blocks[p.target + 1];
            assert_eq!(body.text, next);
            match fragment {
                "Clone" | "map" => assert!(body.language.is_some()),
                "select" => assert!(body.html.contains("<th>Clause</th>")),
                "base" => assert!(body.has_links),
                _ => assert_eq!(body.tag, "dd"),
            }
        }
        Ok(())
    }

    #[test]
    fn mixed_prose_and_previews_respect_authored_targets() -> Result<()> {
        let s = Session::reference_fixture()?;
        let p = s.current.as_ref().unwrap();
        let (blocks, _) = document::parse(
            "<p>λ <a href='https://example.org'>HashMap::new</a> <code>HashMap</code> std::collections::HashMap::new</p>",
            "",
        )?;
        let refs = references(&s.db, &p.hit.id, &blocks)?;
        let row = &refs[&0];
        assert_eq!(row.len(), 3);
        assert_eq!(
            s.preview(&row[0].1).unwrap().title,
            "↗ Opens in browser · https://example.org"
        );
        assert!(s.preview(&row[1].1).unwrap().title.starts_with("HashMap ·"));
        assert!(s.preview(&row[2].1).unwrap().title.contains("HashMap::new"));
        let (blocks, _) = document::parse(
            "<pre data-language='go'>func Lookup() int</pre><p>  λ <code>item</code></p>",
            "",
        )?;
        let preview = excerpt(&p.hit, &blocks, 0);
        assert!(matches!(&preview.snippets[0], Snippet::Code(_, Some(lang)) if lang == "go"));
        assert!(
            matches!(&preview.snippets[1], Snippet::Prose(text, spans) if &text[spans[0].clone()] == "item")
        );
        assert!(!s.can_go_back());
        Ok(())
    }

    #[test]
    fn authored_and_inferred_code_links_coexist() -> Result<()> {
        let s = Session::reference_fixture()?;
        let (blocks, _) = document::parse(
            "<pre>λ <a href='entry.html'>HashMap</a> HashMap HashMap::new missing std::collections::HashMap::new</pre>",
            "",
        )?;
        let refs = references(&s.db, &s.current.unwrap().hit.id, &blocks)?;
        let links = &refs[&0];
        assert_eq!(links.len(), 4);
        assert!(matches!(&links[3].1, Reference::Symbol(hit) if hit.name=="HashMap::new"));
        assert!(matches!(&links[0].1, Reference::Url(url) if url=="entry.html"));
        for (range, link) in &links[1..3] {
            assert!(
                matches!(link, Reference::Symbol(hit) if hit.name==blocks[0].text[range.clone()])
            );
        }
        Ok(())
    }

    #[test]
    fn reference_fixture_anchors_and_cross_page_history() -> Result<()> {
        let mut s = Session::reference_fixture()?;
        let map = s.current.as_ref().unwrap();
        assert_eq!(map.hit.name, "HashMap::entry");
        assert_eq!(map.outline.len(), 26);
        assert!(map.blocks.iter().any(|b| b.tag == "table"));
        let hits = s.db.search("", Some("rust-collections"))?;
        assert_eq!(hits.len(), 30);
        for hit in hits {
            let target = page(&mut s, hit, None)?;
            assert_eq!(target.blocks[target.target].text, target.hit.name);
        }
        s.follow_link("entry.html#or_insert_with")?;
        let entry = s.current.as_ref().unwrap();
        assert_eq!(entry.blocks[entry.target].text, "Entry::or_insert_with");
        assert!(
            entry
                .blocks
                .iter()
                .any(|b| b.language.as_deref() == Some("bash")
                    && b.text.starts_with("# Create a local sandbox"))
        );
        s.back();
        assert_eq!(s.current.unwrap().hit.name, "HashMap::entry");
        Ok(())
    }

    #[test]
    fn scoped_cancel_commit_back() -> Result<()> {
        let mut s = Session::fixtures()?;
        let current = s.current.as_ref().unwrap();
        let original = current.hit.id.clone();
        assert_eq!(current.blocks[current.target].text, "rotate");
        assert!(
            current
                .blocks
                .iter()
                .any(|b| b.html.contains("data:image/png;base64,"))
        );
        assert!(current.blocks.iter().any(|b| b.text == "rotateAxis"));
        s.search(true, "rotate".into())?;
        assert_eq!(
            s.picker
                .as_ref()
                .unwrap()
                .results
                .iter()
                .filter(|m| m.hit.name == "rotate")
                .count(),
            1
        );
        s.cancel();
        assert_eq!(s.current.as_ref().unwrap().hit.id, original);
        assert!(s.back.is_empty());
        s.search(true, "rotateAxis".into())?;
        s.commit()?;
        let current = s.current.as_ref().unwrap();
        assert_eq!(current.blocks[current.target].text, "rotateAxis");
        assert!(current.blocks.iter().any(|b| b.text.contains("UnitVec3")));
        s.back();
        assert_eq!(s.current.as_ref().unwrap().hit.id, original);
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
            .position(|m| {
                m.hit.name == "rotate" && m.hit.source != s.current.as_ref().unwrap().hit.source
            })
            .unwrap();
        s.commit()?;
        let current = s.current.as_ref().unwrap();
        assert!(
            current.blocks[current.target + 1]
                .text
                .contains("true north")
        );
        assert!(
            !current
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
