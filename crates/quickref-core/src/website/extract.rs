//! Strip site chrome and reduce a single DOM to the reader's inert HTML dialect.
//! Keep URL slots separately: page names and surviving targets aren't known yet.
mod navigation;
mod vertex;

pub(super) use navigation::Entry;

use super::go;
use crate::{Result, format, invalid};
use scraper::{ElementRef, Html, Selector};
use std::collections::{HashMap, HashSet};
use url::Url;

#[derive(Default)]
pub(super) struct Page {
    pub(super) title: String,
    pub(super) version: Option<String>,
    pub(super) links: Vec<Url>,
    pub(super) images: Vec<Url>,
    pub(super) symbols: Vec<(String, String, String)>,
    pub(super) anchors: HashSet<String>,
    pub(super) navigation: Vec<Entry>,
    pub(super) headings: HashMap<String, usize>,
    html: String,
    slots: Vec<(usize, &'static str, Url)>,
}

impl Page {
    /// Only retained links can produce an unavailable destination in the reader.
    pub(super) fn hrefs(&self) -> impl Iterator<Item = &Url> {
        self.slots
            .iter()
            .filter_map(|(_, attr, url)| (*attr == "href").then_some(url))
    }

    pub(super) fn rewrite(&self, resolve: &dyn Fn(&Url) -> Option<String>) -> String {
        let mut html = String::with_capacity(self.html.len());
        let mut start = 0;
        for (at, attr, url) in &self.slots {
            html.push_str(&self.html[start..*at]);
            if let Some(target) = resolve(url)
                && (*attr != "src" || !target.contains(':') && !target.starts_with("//"))
            {
                attribute(&mut html, attr, &target);
            }
            start = *at;
        }
        html.push_str(&self.html[start..]);
        html
    }
}

fn escape(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

fn attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape(out, value);
    out.push('"');
}

fn join(base: &Url, raw: &str) -> Option<Url> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 8192 || raw.contains('\\') || raw.chars().any(char::is_control)
    {
        return None;
    }
    // The Hard Problems introduction calls chapter 24 by an obsolete slug.
    // Use the canonical TOC target for both discovery and link rewriting.
    let raw = if base.host_str() == Some("vertex.degree")
        && matches!(base.path(), "/hard/" | "/hard/index.html")
        && raw == "../planar/map-coloring.html"
    {
        "../planar/coloring-maps.html"
    } else {
        raw
    };
    base.join(raw).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.as_str().len() <= 8192
    })
}

fn first<'a>(root: ElementRef<'a>, css: &str) -> Option<ElementRef<'a>> {
    root.select(&Selector::parse(css).unwrap()).next()
}

fn label(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['\u{200b}', '\u{feff}'], "")
}

fn text(el: ElementRef<'_>) -> String {
    label(&el.text().collect::<String>())
}

fn class(el: ElementRef<'_>, name: &str) -> bool {
    el.value().classes().any(|c| c == name)
}

#[derive(Clone, Copy, PartialEq)]
enum Site {
    RailsApi,
    RailsGuides,
    ActualApi,
    Go,
    Vertex,
    Generic,
}

impl Site {
    fn for_url(url: &Url) -> Self {
        match url.host_str() {
            Some("api.rubyonrails.org" | "edgeapi.rubyonrails.org") => Self::RailsApi,
            Some("guides.rubyonrails.org" | "edgeguides.rubyonrails.org") => Self::RailsGuides,
            Some("actualbudget.org") if url.path().starts_with("/docs/api/") => Self::ActualApi,
            Some("pkg.go.dev") => Self::Go,
            Some("vertex.degree") => Self::Vertex,
            _ => Self::Generic,
        }
    }

    fn symbol(
        self,
        el: ElementRef<'_>,
        title: &str,
        visible: &str,
        id: &str,
    ) -> Option<(String, String)> {
        let tag = el.value().name();
        match self {
            Self::Vertex if let Some(kind) = vertex::statement(el) => {
                return vertex::symbol(el, visible, kind);
            }
            Self::Go if let Some(symbol) = go::symbol(el, title) => return Some(symbol),
            Self::RailsApi
                if class(el, "method-title")
                    && let Some(method) = first(el, "b") =>
            {
                let separator = if id.starts_with("method-c-") {
                    '.'
                } else {
                    '#'
                };
                return Some((
                    format!("{title}{separator}{}", text(method)),
                    "Method".into(),
                ));
            }
            Self::ActualApi if tag == "h4" && first(el, "code").is_some() => {
                return Some((label(visible), "Method".into()));
            }
            _ => (),
        }
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some((label(visible), "Section".into())),
            "dt" => {
                // Only shorten a signature when its publisher ID agrees.
                let term = if visible.strip_prefix(id).is_some_and(|s| s.starts_with('(')) {
                    id
                } else {
                    visible
                };
                Some((label(term), "Term".into()))
            }
            _ => None,
        }
    }

    fn version(self, dom: &Html) -> Option<String> {
        let root = dom.root_element();
        let version = match self {
            Self::Go => return go::version(dom),
            Self::RailsApi => text(first(root, "#version-badge")?),
            Self::RailsGuides => first(root, "a[title^='Guides home for v']")?
                .attr("title")?
                .split_whitespace()
                .nth(3)?
                .to_owned(),
            _ => first(root, "meta[name='version']")?
                .attr("content")?
                .to_owned(),
        };
        let version = version.trim().trim_start_matches('v');
        (!version.is_empty() && version.len() <= 100 && !version.chars().any(char::is_control))
            .then(|| version.to_owned())
    }
}

/// Recognize only empty static redirect stubs. A canonical alone is not
/// evidence of equivalence, and scripts never participate in resolution.
pub(super) fn static_redirect(url: &Url, html: &str) -> Option<Url> {
    if html.len() > 8192 || !html.to_ascii_lowercase().contains("refresh") {
        return None;
    }
    let dom = Html::parse_document(html);
    let root = dom.root_element();
    let body = first(root, "body")?;
    if body.child_elements().next().is_some()
        || body.text().any(|s| !s.trim().is_empty())
        || first(root, "base, meta[name=version]").is_some()
    {
        return None;
    }
    let refresh = Selector::parse("head meta[http-equiv=refresh i]").unwrap();
    let canonical = Selector::parse("head link[rel=canonical i]").unwrap();
    let mut redirects = root.select(&refresh);
    let mut canonicals = root.select(&canonical);
    let (delay, value) = redirects.next()?.attr("content")?.split_once(';')?;
    let (key, path) = value.trim().split_once('=')?;
    let dest = join(url, path)?;
    (delay.trim() == "0"
        && key.trim().eq_ignore_ascii_case("url")
        && dest.fragment().is_none()
        && dest != *url
        && dest == join(url, canonicals.next()?.attr("href")?)?
        && redirects.next().is_none()
        && canonicals.next().is_none())
    .then_some(dest)
}

pub(super) fn extract(url: &Url, html: &str) -> Result<Page> {
    if html.len() as u64 > format::MAX_HTML {
        return Err(invalid("Website page is too large"));
    }
    let dom = Html::parse_document(html);
    let root = dom.root_element();
    let site = Site::for_url(url);
    let base = first(root, "base[href]")
        .and_then(|el| join(url, el.attr("href")?))
        .unwrap_or_else(|| url.clone());
    let preferred = match site {
        Site::RailsApi => "#bodyContent, #content",
        Site::RailsGuides => "main article, #article-body",
        Site::Go => go::selector(),
        Site::Vertex => "body",
        _ => ".theme-doc-markdown",
    };
    let content = first(root, preferred)
        .or_else(|| first(root, "main, [role=main], article"))
        .or_else(|| first(root, "#content, .markdown-body, .document"))
        .or_else(|| first(root, "body"))
        .ok_or_else(|| invalid("Missing documentation body"))?;
    let mut page = Page {
        version: site.version(&dom),
        ..Page::default()
    };
    // Navigation is often the *only* site index. Discover it before selecting
    // readable blocks; never keep the parsed tree for the second pass.
    let mut bytes = 0;
    for el in root.select(&Selector::parse("a[href], area[href]").unwrap()) {
        if let Some(link) = el.attr("href").and_then(|href| join(&base, href)) {
            bytes += link.as_str().len();
            if bytes > format::MAX_HTML as usize || page.links.len() >= 20_000 {
                return Err(invalid("Too many links on website page"));
            }
            page.links.push(link);
        }
    }
    page.navigation = navigation::menu(root, site, url, &base);
    let mut kind = "Page";
    let title = first(root, "head title").map(text);
    if site == Site::RailsApi {
        kind = match first(root, ".banner .type").map(text).as_deref() {
            Some("Class") => "Class",
            Some("Module") => "Module",
            _ => kind,
        };
        page.title = title.clone().unwrap_or_default();
    } else if site == Site::Go {
        page.title = first(root, ".UnitHeader-titleHeading")
            .map(text)
            .or_else(|| {
                title
                    .as_deref()?
                    .split_once(" package - ")
                    .map(|(package, _)| package.to_owned())
            })
            .unwrap_or_default();
    }
    if page.title.len() > 500 {
        return Err(invalid("Invalid website page title"));
    }
    if !page.title.is_empty() {
        page.html.push_str("<h1>");
        escape(&mut page.html, &page.title);
        page.html.push_str("</h1>");
    }
    let mut ids = HashMap::new();
    let mut attributes = HashMap::new();
    for el in content.descendent_elements() {
        if site == Site::RailsApi
            && let Some(name) = rails_attribute(el)
        {
            *attributes.entry(name).or_insert(0) += 1;
        }
        for id in [el.attr("id"), legacy_name(el)].into_iter().flatten() {
            if !class(el, "permalink") {
                *ids.entry(id).or_insert(0) += 1;
            }
        }
    }
    let excluded = Selector::parse(
        "head, script, style, template, iframe, frame, object, embed, svg, math, select, textarea,
         noscript, form, nav, footer, dialog, [role=navigation], [role=search], [role=banner],
         [role=contentinfo], :is(#sidebar, #column-side, #toc, #page-header):not(h1,h2,h3,h4,h5,h6), .sidebar, .navbar,
         .breadcrumbs, .guide-index, .sr-only, .visually-hidden, .skip-link, .hash-link, .permalink,
         .headerlink, .Documentation-idLink, .Documentation-declarationLink, .Documentation-toc,
         .theme-doc-toc-mobile, .theme-doc-toc-desktop, .theme-doc-sidebar-menu,
         .wy-menu-vertical, .sphinxsidebar, .md-nav--primary",
    )
    .unwrap();
    let mut builder = Builder {
        page,
        excluded,
        base: &base,
        document: url,
        site,
        vertex: vertex::Counters::default(),
        ids,
        attributes,
        serial: 0,
        text: String::new(),
        pending: Vec::new(),
    };
    builder.element(content, 0, None, None)?;
    let mut page = builder.page;
    if builder.text.trim().is_empty() && (kind == "Page" || page.title.is_empty()) {
        return Err(invalid("No readable static documentation found"));
    }
    if page.title.is_empty() {
        page.title = title
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| url.path().to_owned());
    }
    if page.title.len() > 500 || page.title.chars().any(char::is_control) {
        return Err(invalid("Invalid website page title"));
    }
    if matches!(
        page.title.to_ascii_lowercase().as_str(),
        "404"
            | "404 not found"
            | "404: page not found"
            | "page not found"
            | "access denied"
            | "just a moment..."
            | "sign in"
            | "log in"
    ) {
        return Err(invalid(
            "Expected documentation, not an error or login page",
        ));
    }
    page.symbols
        .insert(0, (page.title.clone(), kind.into(), String::new()));
    Ok(page)
}

fn legacy_name(el: ElementRef<'_>) -> Option<&str> {
    (el.value().name() == "a")
        .then(|| el.attr("name"))
        .flatten()
        .filter(|name| Some(*name) != el.attr("id"))
}

// RDoc links to attribute-i-NAME but does not emit those IDs in its
// attribute table. Only infer a target from a single plain identifier.
fn rails_attribute(el: ElementRef<'_>) -> Option<&str> {
    if el.value().name() != "td"
        || !class(el, "attr-name")
        || !el
            .prev_siblings()
            .find_map(ElementRef::wrap)
            .is_some_and(|cell| class(cell, "attr-rw"))
    {
        return None;
    }
    let mut children = el.children();
    let name = children.next()?.value().as_text()?.trim();
    (children.next().is_none()
        && (1..=500).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .then_some(name)
}

struct Builder<'a> {
    page: Page,
    excluded: Selector,
    base: &'a Url,
    document: &'a Url,
    site: Site,
    vertex: vertex::Counters,
    ids: HashMap<&'a str, usize>,
    attributes: HashMap<&'a str, usize>,
    serial: usize,
    text: String,
    pending: Vec<String>,
}

fn language(el: ElementRef<'_>) -> Option<&str> {
    el.attr("data-language")
        .or_else(|| el.attr("data-lang"))
        .or_else(|| {
            el.attr("class")?.split_ascii_whitespace().find_map(|c| {
                c.strip_prefix("language-")
                    .or_else(|| c.strip_prefix("lang-"))
                    .or_else(|| c.strip_prefix("highlight-source-"))
                    .or_else(|| {
                        matches!(c, "ruby" | "erb" | "sql" | "console" | "irb" | "yaml")
                            .then_some(c)
                    })
            })
        })
        .filter(|s| {
            (1..=40).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_+-#.".contains(&b))
        })
}

fn image(document: &Url, base: &Url, el: ElementRef<'_>) -> Option<Url> {
    // Select one URL, not a retry list. Do not split commas inside data URLs
    // or query strings into invented relative paths.
    let responsive = el.attr("srcset").and_then(|set| {
        set.split_ascii_whitespace()
            .next()
            .map(|s| s.trim_end_matches(','))
    });
    let mut fallback = None;
    for raw in [el.attr("src"), el.attr("data-src"), responsive]
        .into_iter()
        .flatten()
    {
        let Some(url) = join(base, raw) else { continue };
        let unsupported = url.path().rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(ext.to_ascii_lowercase().as_str(), "svg" | "gif" | "avif")
        });
        if url.origin() == document.origin()
            && url.as_str().len() <= 2048
            && super::safe_url(&url)
            && !unsupported
        {
            return Some(url);
        }
        // Preserve the original omission warning if nothing usable was offered.
        fallback.get_or_insert(url);
    }
    fallback
}

fn skip(el: ElementRef<'_>, site: Site) -> bool {
    let tag = el.value().name();
    let role = el.attr("role");
    if site == Site::Go
        && (class(el, "UnitDirectories-mobileSynopsis")
            || (tag == "img"
                && el
                    .attr("src")
                    .is_some_and(|src| src.starts_with("/static/shared/icon/"))))
    {
        return true;
    }
    if role != Some("tabpanel")
        && (el.attr("hidden").is_some()
            || el.attr("aria-hidden") == Some("true")
            || class(el, "hidden")
            || el
                .attr("style")
                .is_some_and(|s| s.replace(' ', "").contains("display:none")))
    {
        return true;
    }
    if tag == "button" && role != Some("tab") {
        return !el
            .next_siblings()
            .find_map(ElementRef::wrap)
            .is_some_and(|next| next.attr("role") == Some("tabpanel"));
    }
    if site == Site::RailsGuides
        && tag == "span"
        && el
            .parent()
            .and_then(ElementRef::wrap)
            .is_some_and(|p| class(p, "anchorlink"))
    {
        return true;
    }
    if site == Site::RailsApi && class(el, "source-link") {
        return true;
    }
    tag == "a"
        && el.attr("href").is_some_and(|s| s.starts_with('#'))
        && matches!(text(el).as_str(), "¶" | "#" | "§")
}

impl Builder<'_> {
    fn generated(&mut self) -> String {
        loop {
            self.serial += 1;
            let id = format!("qr-section-{}", self.serial);
            if !self.ids.contains_key(id.as_str()) {
                return id;
            }
        }
    }

    fn unique(&self, id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 2048
            && !id.chars().any(char::is_control)
            && self.ids.get(id) == Some(&1)
    }

    fn element(
        &mut self,
        el: ElementRef<'_>,
        depth: usize,
        block: Option<&str>,
        footnote: Option<usize>,
    ) -> Result<()> {
        if depth > 192 || self.page.html.len() as u64 > format::MAX_HTML {
            return Err(invalid("Website page is too large or deeply nested"));
        }
        if self.excluded.matches(&el) || skip(el, self.site) {
            return Ok(());
        }
        let source = el.value().name();
        let vertex = self.site == Site::Vertex;
        if vertex {
            if source == "ul" && class(el, "breadcrumb") {
                return self.breadcrumb(el, depth);
            }
            if source == "ol"
                && class(el, "toc")
                && matches!(self.document.path(), "/contents" | "/contents.html")
            {
                return self.contents(el);
            }
        }
        // A native reader block is the finest jump target. Never advertise
        // the table itself for a row, or a paragraph for an inline position.
        let split_go = self.site == Site::Go
            && block == Some("pre")
            && source == "span"
            && el.attr("data-kind").is_some()
            && el.attr("id").is_some()
            && el.parent().and_then(ElementRef::wrap).is_some_and(|p| {
                // In grouped fields pkg.go.dev can leave the first span open
                // around later lines. Never split an inline name or a link.
                p.value().name() == "pre"
                    || (el.prev_sibling().is_some()
                        && self.text.ends_with('\n')
                        && el
                            .ancestors()
                            .filter_map(ElementRef::wrap)
                            .take_while(|a| a.value().name() != "pre")
                            .all(|a| a.value().name() == "span" && a.attr("data-kind").is_some()))
            });
        // A list normally occupies one reader block. Give each Markdown footnote
        // its own numbered destination, but never split a surrounding table/list.
        let notes = source == "ol"
            && block.is_none()
            && el.attr("start").is_none()
            && el.attr("reversed").is_none()
            && ((vertex && class(el, "bibliography"))
                || el.parent().and_then(ElementRef::wrap).is_some_and(|p| {
                    p.attr("data-footnotes").is_some()
                        || (vertex
                            && (class(p, "footnotes") || p.attr("role") == Some("doc-endnotes")))
                }))
            && el
                .child_elements()
                .all(|item| item.value().name() == "li" && item.attr("value").is_none());
        let tag = match source {
            // RDoc uses layout tables for entire sections, including nested
            // headings. Ordinary data tables still form a single reader block.
            "table"
                if self.site == Site::RailsApi
                    && block.is_none()
                    && el
                        .prev_siblings()
                        .find_map(ElementRef::wrap)
                        .is_some_and(|h| {
                            h.value().name() == "h2"
                                && class(h, "sectiontitle")
                                && matches!(text(h).as_str(), "Attributes" | "Constants")
                        }) =>
            {
                "div"
            }
            // Keep `Name = Value` together. Only the separate description
            // row needs to expose nested headings as individual blocks.
            "tr" if self.site == Site::RailsApi
                && block.is_none()
                && el.child_elements().any(|cell| class(cell, "attr-value")) =>
            {
                "p"
            }
            "td" if self.site == Site::RailsApi && block == Some("p") => "span",
            "tbody" | "tr" | "td" if self.site == Site::RailsApi && block.is_none() => {
                if class(el, "attr-name") {
                    "strong"
                } else {
                    "div"
                }
            }
            _ if notes || footnote.is_some() => "div",
            "details" | "summary" if vertex => source,
            // Generic Q&A can collapse safely when it won't hide an indexed
            // destination. Keep open disclosures and API sections expanded.
            "details"
                if self.site == Site::Generic
                    && block.is_none()
                    && el.attr("open").is_none()
                    && el.child_elements().any(|e| e.value().name() == "summary")
                    && first(
                        el,
                        "h1,h2,h3,h4,h5,h6,[id],a[name],details,pre,table,figure",
                    )
                    .is_none() =>
            {
                "details"
            }
            "summary" if block == Some("details") => "summary",
            "body" | "details" => "div",
            // pkg.go.dev wraps deprecated declarations in a summary. A paragraph
            // would swallow the heading's target and be auto-closed on reparse.
            "summary"
                if el.child_elements().any(|child| {
                    matches!(
                        child.value().name(),
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                    )
                }) =>
            {
                "div"
            }
            "summary" => "p",
            "button" => "strong",
            "br" if block == Some("pre") => {
                self.page.html.push('\n');
                return Ok(());
            }
            "span" if split_go => {
                self.page.html.push_str("</pre>");
                "pre"
            }
            "span" | "div" if block == Some("pre") => "",
            "a" | "abbr" | "article" | "aside" | "b" | "blockquote" | "caption" | "cite"
            | "code" | "dd" | "div" | "dl" | "dt" | "em" | "figcaption" | "figure" | "h1"
            | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "i" | "kbd" | "li" | "main"
            | "mark" | "ol" | "p" | "pre" | "s" | "samp" | "section" | "small" | "span"
            | "strong" | "sub" | "sup" | "table" | "tbody" | "td" | "th" | "thead" | "tfoot"
            | "tr" | "ul" | "var" | "br" | "hr" | "img" | "wbr" => source,
            _ if el.attr("id").is_some() && block.is_none() => "div",
            _ => "",
        };
        let heading = matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") && block.is_none();
        let mut id = None;
        let mut name = None;
        // The native reader indexes descendants of each block. Pandoc uses
        // inline reference IDs and empty labels on numbered conditions.
        let label_anchor = vertex && tag == "span" && el.attr("data-label").is_some();
        let book_target = vertex
            && (matches!(tag, "li" | "figure")
                || (tag == "a" && class(el, "footnote-ref"))
                || label_anchor);
        if block.is_none() || split_go || book_target {
            id = el.attr("id").filter(|s| self.unique(s)).map(str::to_owned);
            if self.site == Site::RailsApi
                && el.attr("id").is_none()
                && let Some(name) = rails_attribute(el)
                && self.attributes.get(name) == Some(&1)
            {
                let inferred = format!("attribute-i-{name}");
                if !self.ids.contains_key(inferred.as_str()) {
                    id = Some(inferred);
                }
            }
            name = legacy_name(el).filter(|s| self.unique(s));
            // Some generators put an empty anchor inside the heading or term.
            // Promote it to the containing block rather than losing the link.
            if id.is_none()
                && (heading || tag == "dt")
                && let Some(anchor) = el.child_elements().next()
                && anchor.value().name() == "a"
                && !self.excluded.matches(&anchor)
                && !skip(anchor, self.site)
            {
                id = anchor
                    .attr("id")
                    .or_else(|| legacy_name(anchor))
                    .filter(|s| self.unique(s))
                    .map(str::to_owned);
            }
            if id.is_none() && (heading || (vertex && vertex::statement(el).is_some())) {
                id = Some(self.generated());
            }
        }
        let before = self.text.len();
        if !tag.is_empty() {
            self.page.html.push('<');
            self.page.html.push_str(tag);
            if let Some(id) = &id {
                attribute(&mut self.page.html, "id", id);
            }
            if let Some(name) = name {
                attribute(&mut self.page.html, "name", name);
            }
            self.attributes(el, tag);
            self.page.html.push('>');
            if vertex && let Some(prefix) = self.vertex.prefix(el) {
                self.text.push_str(&prefix);
                escape(&mut self.page.html, &prefix);
            }
            if let Some(n) = footnote {
                self.page.html.push_str(&format!("<strong>[{n}]</strong>"));
            }
            if self.site == Site::RailsGuides && class(el, "interstitial") {
                for (kind, label) in [
                    ("warning", "Warning"),
                    ("note", "Note"),
                    ("info", "Info"),
                    ("tip", "Tip"),
                ] {
                    if class(el, kind) {
                        self.page.html.push_str("<strong>");
                        self.page.html.push_str(label);
                        self.page.html.push_str("</strong>");
                    }
                }
            }
        }
        let child_block = match tag {
            "details" if !vertex => Some("details"),
            "" | "article" | "main" | "section" | "div" | "figure" | "details" | "header"
            | "aside" | "dl" => block,
            _ => block.or(Some(tag)),
        };
        let mut number = 0;
        for child in el.children() {
            if let Some(el) = ElementRef::wrap(child) {
                let note = (notes && el.value().name() == "li").then(|| {
                    number += 1;
                    number
                });
                self.element(el, depth + 1, child_block, note)?;
            } else if let Some(text) = child.value().as_text() {
                if !text.trim().is_empty() {
                    self.page.anchors.extend(self.pending.drain(..));
                }
                if vertex {
                    vertex::symbol_text(&mut self.text, el, text);
                } else {
                    self.text.push_str(text);
                }
                escape(&mut self.page.html, text);
            }
        }
        // In Actual's API signatures, parameter types are absolutely positioned
        // immediately before their names. Preserve the hints without joining words.
        if self.site == Site::ActualApi
            && tag == "span"
            && el
                .attr("style")
                .is_some_and(|s| s.contains("position:absolute"))
        {
            self.page.html.push(' ');
        }
        if !split_go && !matches!(tag, "" | "br" | "hr" | "img" | "wbr") {
            self.page.html.push_str("</");
            self.page.html.push_str(tag);
            self.page.html.push('>');
        }
        let visible = self.text[before..].trim();
        if visible.is_empty() {
            if vertex && tag == "figure" && first(el, "img").is_some() {
                self.page.anchors.extend(id);
            } else if tag == "a" || class(el, "legacy-anchor") || label_anchor {
                self.pending.extend(id);
                self.pending.extend(name.map(str::to_owned));
            }
            return Ok(());
        }
        if let Some(name) = name {
            self.page.anchors.insert(name.to_owned());
        }
        if let Some(id) = id {
            self.page.anchors.insert(id.clone());
            let Some((name, kind)) = self.site.symbol(el, &self.page.title, visible, &id) else {
                return Ok(());
            };
            if name.is_empty() || name.len() > 500 || name.chars().any(char::is_control) {
                return Ok(());
            }
            if tag == "h1" && self.page.title.is_empty() {
                self.page.title = name.clone();
            }
            if tag != "h1" || name != self.page.title {
                if heading {
                    self.page
                        .headings
                        .insert(id.clone(), usize::from(tag.as_bytes()[1] - b'0'));
                }
                self.page.symbols.push((name, kind, id));
            }
        }
        Ok(())
    }

    fn attributes(&mut self, el: ElementRef<'_>, tag: &str) {
        if let Some(mode) = crate::render::math_mode(el.value()) {
            attribute(&mut self.page.html, "data-math", mode);
        }
        if matches!(tag, "div" | "pre" | "code") {
            let lang = language(el).or_else(|| match self.site {
                Site::Go if tag == "pre" => Some("go"),
                Site::RailsApi if tag == "pre" => Some("ruby"),
                _ => None,
            });
            if let Some(lang) = lang {
                attribute(&mut self.page.html, "data-language", lang);
            }
        }
        let attrs: &[&str] = match tag {
            "td" | "th" => &["rowspan", "colspan"],
            "img" => &["alt", "title"],
            _ => &[],
        };
        for attr in attrs {
            if let Some(value) = el.attr(attr).filter(|v| v.len() <= 8192) {
                attribute(&mut self.page.html, attr, value);
            }
        }
        let (attr, url) = match tag {
            "a" => (
                "href",
                el.attr("href").and_then(|href| join(self.base, href)),
            ),
            "img" => ("src", image(self.document, self.base, el)),
            _ => return,
        };
        if let Some(url) = url {
            if tag == "img" {
                if self.page.images.len() >= 128 {
                    return;
                }
                self.page.images.push(url.clone());
            }
            self.page.slots.push((self.page.html.len(), attr, url));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, html: &str) -> Page {
        extract(&Url::parse(url).unwrap(), html).unwrap()
    }

    #[test]
    fn rails_api_preserves_method_signatures_and_exact_legacy_landings() {
        let p = page(
            "https://api.rubyonrails.org/classes/ActiveRecord/Relation.html",
            r##"
            <title>ActiveRecord::Relation</title>
            <div class="banner"><span class="type">Class</span><div id="version-badge">v8.1.4.1</div></div>
            <main id="bodyContent"><div id="content"><span id="label-Intro" class="legacy-anchor"></span>
            <h1 id="intro">Introduction</h1>
            <h3 class="title method-title" id="method-c-new"><b>new</b>(model)
              <a name="method-c-new" class="permalink" href="#method-c-new">Link</a></h3>
            <h3 class="title method-title" id="method-i-exists-3F"><b>exists?</b>(conditions = :none)</h3>
            <div class="sourcecode"><p class="source-link">show</p>
            <div class="dyn-source"><pre><span class="ruby-keyword">def</span> exists?</pre></div></div></div></main>"##,
        );
        assert_eq!(p.version.as_deref(), Some("8.1.4.1"));
        assert_eq!(
            p.symbols[0],
            ("ActiveRecord::Relation".into(), "Class".into(), "".into())
        );
        assert_eq!(
            p.symbols[2],
            (
                "ActiveRecord::Relation.new".into(),
                "Method".into(),
                "method-c-new".into()
            )
        );
        assert_eq!(
            p.symbols[3],
            (
                "ActiveRecord::Relation#exists?".into(),
                "Method".into(),
                "method-i-exists-3F".into()
            )
        );
        assert!(p.anchors.contains("bodyContent") && p.anchors.contains("label-Intro"));
        let html = p.rewrite(&|_| None);
        assert!(html.contains("<b>exists?</b>(conditions = :none)"));
        assert!(html.contains(r#"<pre data-language="ruby">def exists?"#));
        assert!(!html.contains("show") && !html.contains("Link"));
    }

    #[test]
    fn rails_guide_keeps_the_introduction_but_not_chapter_navigation_or_feedback() {
        let p = page(
            "https://guides.rubyonrails.org/active_record_basics.html",
            r##"
            <a title="Guides home for v8.1.4.1 Guides" href="index.html">Guides</a>
            <main><article><header id="feature"><h1>Active Record Basics</h1><p>Intro</p></header>
            <nav><a href="associations.html">Chapters</a></nav><section id="article-body">
            <h2 id="create"><a class="anchorlink" href="#create"><span>5.1.</span> Create</a></h2>
            <div class="interstitial warning"><p>Check first.</p></div>
            <pre><code class="highlight ruby"><span>Book</span>.new</code></pre><button>Copy</button>
            </section><footer><h2>Feedback</h2></footer></article></main>"##,
        );
        assert_eq!(p.title, "Active Record Basics");
        assert_eq!(p.version.as_deref(), Some("8.1.4.1"));
        assert_eq!(p.symbols[1].0, "Create");
        assert!(p.links.iter().any(|u| u.path() == "/associations.html"));
        let html = p.rewrite(&|_| None);
        assert!(html.contains("<strong>Warning</strong>"));
        assert!(html.contains("Intro") && html.contains(r#"<code data-language="ruby">Book.new"#));
        assert!(!html.contains("Chapters") && !html.contains("Feedback") && !html.contains("Copy"));
    }

    #[test]
    fn actual_budget_docusaurus_methods_prism_lines_and_images() {
        let p = page(
            "https://actualbudget.org/docs/api/reference",
            r##"
            <main><aside>Table of Contents</aside><article><div class="theme-doc-markdown markdown">
            <header><h1>API Reference</h1></header><h4 id="getbudgetmonths"><code>getBudgetMonths</code><a class="hash-link" href="#getbudgetmonths">&#8203;</a></h4>
            <div><code>getBudgetMonths() → Promise&lt;month[]&gt;</code></div>
            <div class="language-js"><pre><code><div class="token-line"><span>if (ok)</span><br></div><div class="token-line">  run();<br></div></code></pre></div>
            <img src="/assets/images/setup.webp" alt="setup"></div><footer>Edit</footer></article></main>"##,
        );
        assert_eq!(
            p.symbols[1],
            (
                "getBudgetMonths".into(),
                "Method".into(),
                "getbudgetmonths".into()
            )
        );
        assert_eq!(
            p.images[0].as_str(),
            "https://actualbudget.org/assets/images/setup.webp"
        );
        let html = p.rewrite(&|_| Some("diagram.webp".into()));
        assert!(html.contains("getBudgetMonths() → Promise&lt;month[]&gt;"));
        assert!(html.contains("if (ok)\n  run();\n"));
        assert!(html.contains("src=\"diagram.webp\""));
        assert!(!html.contains("Edit") && !html.contains("Table of Contents"));
    }

    #[test]
    fn go_declarations_start_separate_visible_blocks() {
        let p = page(
            "https://pkg.go.dev/net/http",
            r#"<h1 class="UnitHeader-titleHeading">http</h1>
            <div class="UnitDetails-content"><h4 id="Get" data-kind="function">func Get</h4>
            <pre>const (
<span id="A" data-kind="constant"> A = 100
</span><span id="B" data-kind="constant"> B = 200
</span>)</pre></div>"#,
        );
        assert_eq!(p.symbols[1].0, "http.Get");
        assert_eq!(
            p.symbols[3],
            ("http.B".into(), "Constant".into(), "B".into())
        );
        let html = p.rewrite(&|_| None);
        assert!(html.contains("</pre><pre id=\"B\" data-language=\"go\"> B = 200"));
        let dom = Html::parse_document(&html);
        assert_eq!(
            dom.select(&Selector::parse("pre").unwrap())
                .flat_map(|el| el.text())
                .collect::<String>(),
            "const (\n A = 100\n B = 200\n)"
        );
    }

    #[test]
    fn base_aware_discovery_localizes_allowed_references_only() {
        let p = page(
            "https://docs.example/start",
            r##"
            <base href="/docs/v2/"><nav><a href="overview">Overview</a></nav>
            <article><h1 onclick="bad()">Manual &amp; Tools</h1>
            <a href="../tips#caf%C3%A9">Read</a><a href="javascript:bad()">Script</a>
            <a href="https://outside.example/?x=1&amp;y=2">External</a>
            <img srcset="a.png 1x, b.png 2x" onerror="bad()"><img src="https://outside.example/x.png" alt="&quot;Missing&quot;">
            <iframe>bad()</iframe><style>bad()</style><script>bad()</script></article>"##,
        );
        assert_eq!(p.links[0].as_str(), "https://docs.example/docs/v2/overview");
        assert_eq!(p.title, "Manual & Tools");
        assert_eq!(p.hrefs().collect::<Vec<_>>(), [&p.links[1], &p.links[2]]);
        let html = p.rewrite(&|url| {
            Some(match url.as_str() {
                "https://docs.example/docs/tips#caf%C3%A9" => "offline.html#caf%C3%A9".into(),
                "https://docs.example/docs/v2/a.png" => "image.png".into(),
                _ => url.to_string(),
            })
        });
        assert!(html.contains("href=\"offline.html#caf%C3%A9\""));
        assert!(html.contains("href=\"https://outside.example/?x=1&amp;y=2\""));
        assert!(html.contains("src=\"image.png\"") && html.contains("&quot;Missing&quot;"));
        assert!(!html.contains("bad()") && !html.contains("x.png") && !html.contains("Overview"));
        assert!(!p.rewrite(&|_| None).contains("href="));
    }

    #[test]
    fn only_visible_precise_destinations_and_stable_generated_headings() {
        let p = page(
            "https://docs.example/",
            r#"<h1>Terms</h1><a name="legacy"></a>
            <section id="wrapper"><h2>Unnumbered</h2><p id="qr-section-1">A <span id="inline">word</span></p></section>
            <dl><dt id="dict.get">dict.get</dt><dd>lookup</dd></dl>
            <table><tr id="row"><td>cell</td></tr></table>
            <button>Python</button><div hidden role="tabpanel"><pre>  hello</pre></div>
            <h2 id="same">Alpha</h2><h2 id="same">Beta</h2><h2 hidden id="hidden">Hidden</h2>
            <a name="trailing"></a>"#,
        );
        for id in ["legacy", "wrapper", "dict.get", "qr-section-1"] {
            assert!(p.anchors.contains(id));
        }
        for id in ["inline", "row", "same", "hidden", "trailing"] {
            assert!(!p.anchors.contains(id));
        }
        let html = p.rewrite(&|_| None);
        assert!(html.contains("Python") && html.contains("  hello"));
        assert_eq!(p.symbols[1].2, "qr-section-3");
        assert_eq!(p.symbols[2].0, "dict.get");
        for (_, _, id) in &p.symbols[1..] {
            assert!(p.anchors.contains(id));
            assert!(html.contains(&format!("id=\"{id}\"")));
        }
    }

    #[test]
    fn definition_and_legacy_heading_anchors_own_their_reader_blocks() {
        let p = page(
            "https://docs.example/",
            include_str!("../../../../fixtures/fidelity.quickref/pages/examples.html"),
        );
        assert!(
            p.symbols
                .contains(&("dict.get".into(), "Term".into(), "dict.get".into()))
        );
        assert!(p.anchors.contains("Clone") && p.anchors.contains("base"));
        assert!(p.rewrite(&|_| None).contains("dict.get(key, default=None)"));
        let p = page(
            "https://docs.example/",
            r#"<h2><a name="lookup"></a>Lookup</h2>"#,
        );
        assert_eq!(p.symbols[1].2, "lookup");
        assert!(p.rewrite(&|_| None).contains(r#"<h2 id="lookup">"#));
    }

    #[test]
    fn simple_questions_collapse_but_linked_sections_stay_visible() {
        let p = page(
            "https://docs.example/",
            r#"<h1>Questions</h1>
            <details><summary>Why?</summary><p>Because.</p></details>
            <details open><summary>Read</summary><p>Instructions</p></details>
            <details><summary>More</summary><h2 id="part">Part</h2></details>"#,
        );
        let html = p.rewrite(&|_| None);
        assert!(html.contains("<details><summary>Why?</summary>"));
        assert_eq!(html.matches("<details>").count(), 1);
        assert!(p.anchors.contains("part"));
    }

    #[test]
    fn vertex_chapter_link_matches_the_contents() {
        let p = page(
            "https://vertex.degree/hard/",
            r#"<p><a href="../planar/map-coloring.html">Chapter 24</a></p>"#,
        );
        assert_eq!(
            p.hrefs().next().unwrap().path(),
            "/planar/coloring-maps.html"
        );
    }

    #[test]
    fn declines_script_shells_and_excessive_nesting() {
        let url = Url::parse("https://example.org/docs").unwrap();
        assert!(
            extract(
                &url,
                "<title>App</title><nav>Home</nav><main><script>Load()</script></main>"
            )
            .is_err()
        );
        assert!(extract(&url, "<main><h1>Page Not Found</h1></main>").is_err());
        assert!(extract(&url, &format!("{}Text", "<div>".repeat(260))).is_err());
    }
}
