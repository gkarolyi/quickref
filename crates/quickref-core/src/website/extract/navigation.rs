//! Read the publisher's menu before the reader strips site chrome. A link in
//! prose, an unlabeled navbar or a sitemap is discovery evidence, not a tree.
use super::{ElementRef, Selector, Site, Url, class, first, join, text};

pub(in super::super) struct Entry {
    pub level: usize,
    pub title: String,
    pub url: Option<Url>,
}

pub(super) fn menu(root: ElementRef<'_>, site: Site, url: &Url, base: &Url) -> Vec<Entry> {
    let mut entries = vec![];
    let selector = match site {
        Site::Vertex | Site::RailsApi => return entries,
        Site::Go => {
            let packages = Selector::parse(".UnitDirectories-table a[href]").unwrap();
            return root
                .select(&packages)
                .take(20_000)
                .map(|el| Entry {
                    level: 1,
                    title: text(el),
                    url: el.attr("href").and_then(|raw| join(base, raw)),
                })
                .collect();
        }
        Site::RailsGuides => {
            // The guides landing page uses a heading and definition list per
            // category. Descriptions can contain unrelated cross-references.
            if matches!(url.path(), "/" | "/index.html")
                && let Some(index) = first(root, "main, #article-body")
            {
                for el in index
                    .select(&Selector::parse("h2, h3, dt a[href]").unwrap())
                    .take(20_000)
                {
                    entries.push(Entry {
                        level: if el.value().name() == "a" { 2 } else { 1 },
                        title: text(el),
                        url: el.attr("href").and_then(|raw| join(base, raw)),
                    });
                }
                if entries.iter().any(|e| e.url.is_some()) {
                    return entries;
                }
                entries.clear();
            }
            "#guides, #guides-index, #guides-menu, #guidesMenu, .guides-index, nav[aria-label='Guides' i]"
        }
        Site::Generic | Site::ActualApi => {
            ".theme-doc-sidebar-menu, .md-nav--primary, .wy-menu-vertical, .sphinxsidebar, \
             .sidebar .chapter, #sidebar .chapter, nav[aria-label='Documentation' i], \
             nav[aria-label='Docs sidebar' i]"
        }
    };
    if let Some(menu) = first(root, selector) {
        walk(menu, base, 1, 0, &mut entries);
    }
    entries
}

// Levels follow nested lists, not URL path components. The extra DOM bound
// applies to wrappers too: a hostile sidebar may be outside the readable body.
fn walk(root: ElementRef<'_>, base: &Url, level: usize, depth: usize, entries: &mut Vec<Entry>) {
    if depth >= 96 || level > 32 {
        return;
    }
    let mut group = 0;
    for el in root.child_elements() {
        if entries.len() >= 20_000 {
            return;
        }
        let tag = el.value().name();
        if matches!(
            tag,
            "script" | "style" | "template" | "footer" | "svg" | "form"
        ) || class(el, "md-nav--secondary")
            || class(el, "breadcrumbs")
            || matches!(el.attr("rel"), Some("prev" | "next"))
        {
            continue;
        }
        let caption =
            class(el, "caption") || class(el, "part-title") || matches!(tag, "h2" | "h3" | "h4");
        if caption || matches!(tag, "a" | "label" | "button" | "summary") {
            let title = text(el);
            if title.is_empty() || class(el, "md-nav__title") {
                continue;
            }
            let url = el
                .attr("href")
                .filter(|s| s.trim() != "#")
                .and_then(|s| join(base, s));
            entries.push(Entry {
                level: if caption { level } else { level + group },
                title,
                url,
            });
            if caption {
                group = 1;
            }
        } else {
            let nested = usize::from(matches!(tag, "ul" | "ol"));
            walk(el, base, level + group + nested, depth + 1, entries);
        }
    }
}
