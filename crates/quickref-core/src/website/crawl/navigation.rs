//! Resolve publisher menus only after redirects, release checks and anchor
//! extraction. Never use the reader's external-link fallback for navigation.
use super::{HashMap, HashSet, Plan, Saved, Snapshot, Symbol, Url, extract, format, is_go, target};
use crate::NavigationNode;

#[derive(Default)]
pub(super) struct Contents {
    menu: Vec<NavigationNode>,
    coverage: (usize, usize),
    // Indices into the final symbol list, keyed by the parent's encoded target.
    children: HashMap<String, Vec<usize>>,
}

fn node(
    id: usize,
    parent: Option<String>,
    title: String,
    target: Option<String>,
) -> NavigationNode {
    NavigationNode {
        id: id.to_string(),
        parent,
        title,
        target,
        symbol_id: None,
    }
}

impl Contents {
    pub(super) fn menu(
        &mut self,
        snapshot: &Snapshot,
        plan: &Plan,
        root: &Url,
        saved: &Saved,
        page: &extract::Page,
    ) {
        // The Rails API crawl is exclusively the publisher's search inventory.
        // Only an RDoc banner identifies a class/module; don't infer namespaces
        // from slashes or turn links to source files into contents entries.
        if root.host_str() == Some("api.rubyonrails.org") && root.path() == "/" {
            if matches!(page.symbols[0].1.as_str(), "Class" | "Module") {
                self.menu.push(node(
                    self.menu.len(),
                    None,
                    page.title.clone(),
                    Some(saved.path.clone()),
                ));
            }
            return;
        }
        if page.navigation.is_empty() && !is_go(root) {
            return;
        }
        let mut menu = vec![];
        let mut parents = Vec::new();
        let mut seen = HashSet::new();
        if is_go(root) {
            // Only the pinned root directory is an inventory. Package pages
            // also link to sibling packages and to other releases.
            if saved.path != "index.html" {
                return;
            }
            menu.push(node(0, None, page.title.clone(), Some(saved.path.clone())));
            parents.push((0, "0".to_owned()));
            seen.insert(saved.path.clone());
        }
        for entry in &page.navigation {
            while parents
                .last()
                .is_some_and(|(level, _)| *level >= entry.level)
            {
                parents.pop();
            }
            if !format::label(&entry.title, 500) {
                continue;
            }
            let target = entry
                .url
                .as_ref()
                .filter(|url| !is_go(root) || snapshot.aliases.contains_key(url))
                .and_then(|url| snapshot.resolve(url, plan, root).ok())
                .filter(|path| {
                    crate::navigation::target(path).is_some() && seen.insert(path.clone())
                });
            let parent = parents.last().map(|(_, id)| id.clone());
            let item = node(menu.len(), parent, entry.title.clone(), target);
            parents.push((entry.level, item.id.clone()));
            menu.push(item);
        }
        // Sidebars are often repeated on every page. Keep one coherent menu,
        // preferring the most complete captured set rather than merging copies.
        let pages: HashSet<_> = seen
            .iter()
            .map(|href| href.split('#').next().unwrap())
            .collect();
        let coverage = (pages.len(), seen.len());
        if coverage <= self.coverage {
            return;
        }
        self.coverage = coverage;
        let mut live = HashSet::new();
        for item in menu.iter().rev() {
            if item.target.is_some() || live.contains(&item.id) {
                live.extend(item.parent.clone());
            }
        }
        menu.retain(|item| item.target.is_some() || live.contains(&item.id));
        self.menu = menu;
    }

    // Use the same visible, validated destinations as search. Heading rank
    // gives section ancestry; Go also explicitly identifies method receivers.
    pub(super) fn outline(
        &mut self,
        path: &str,
        symbols: &[Symbol],
        start: usize,
        headings: &HashMap<String, usize>,
    ) {
        let mut sections = vec![];
        let mut types = HashSet::new();
        for (index, symbol) in symbols.iter().enumerate().skip(start) {
            let Some((_, fragment)) = symbol.target.split_once('#') else {
                continue;
            };
            let Some(id) = format::decode(fragment) else {
                continue;
            };
            if let Some(level) = headings.get(&id) {
                while sections.last().is_some_and(|(rank, _)| rank >= level) {
                    sections.pop();
                }
            }
            let mut parent = sections.last().map_or(path, |(_, href)| *href).to_owned();
            if symbol.kind == "Type" {
                types.insert(id.clone());
            } else if matches!(symbol.kind.as_str(), "Method" | "Field")
                && let Some((receiver, _)) = id.split_once('.')
                && types.contains(receiver)
            {
                parent = target(path, receiver);
            }
            self.children.entry(parent).or_default().push(index);
            if symbol.kind == "Section"
                && let Some(&level) = headings.get(&id)
            {
                sections.push((level, symbol.target.as_str()));
            }
        }
    }

    pub(super) fn finish(self, symbols: &[Symbol]) -> Vec<NavigationNode> {
        let explicit: HashSet<_> = self
            .menu
            .iter()
            .filter_map(|n| n.target.as_deref())
            .collect();
        let mut result = vec![];
        for item in &self.menu {
            let mut stack = vec![item.clone()];
            while let Some(current) = stack.pop() {
                if let Some(children) = current
                    .target
                    .as_ref()
                    .and_then(|href| self.children.get(href))
                {
                    // A page with its own explicit section list already has
                    // publisher-defined order. Don't prepend unlisted headings
                    // (e.g. Footnotes) ahead of the first listed section.
                    let listed_sections = children.iter().any(|&i| {
                        symbols[i].kind == "Section"
                            && explicit.contains(symbols[i].target.as_str())
                    });
                    for &index in children.iter().rev() {
                        let symbol = &symbols[index];
                        if explicit.contains(symbol.target.as_str())
                            || (listed_sections && symbol.kind == "Section")
                        {
                            continue;
                        }
                        let mut child = node(
                            index,
                            Some(current.id.clone()),
                            symbol.name.clone(),
                            Some(symbol.target.clone()),
                        );
                        child.id.insert(0, 's');
                        stack.push(child);
                    }
                }
                result.push(current);
                // Preserve the complete publisher menu instead of truncating a
                // large API reference in the middle of a declaration list.
                if result.len() + stack.len() > 50_000 {
                    return self.menu;
                }
            }
        }
        result
    }
}
