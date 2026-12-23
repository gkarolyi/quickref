//! Optional pack navigation. Validate against the staged copy, not the import path.
use crate::{DocumentLink, LocalTarget, Result, format, invalid, render};
use cap_std::fs::Dir;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_NODES: usize = 50_000;
const MAX_LEVELS: usize = 64;
const PATH_ENCODE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'.')
    .remove(b'-')
    .remove(b'_');
const LEGACY: &str = "quickref-book.html";

/// One entry in an installation's ordered contents tree. IDs are local to that
/// installation; `symbol_id` is assigned by the library, never by the publisher.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NavigationNode {
    pub id: String,
    pub parent: Option<String>,
    pub title: String,
    /// Encoded href relative to the pack's pages directory, or None for a group.
    pub target: Option<String>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub symbol_id: Option<i64>,
}

pub(crate) fn read(root: &Dir) -> Result<Option<Vec<u8>>> {
    let file = "navigation.json";
    match root.symlink_metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => format::read(root, file, 16 << 20).map(Some),
    }
}

pub(crate) fn target(href: &str) -> Option<LocalTarget> {
    // Unlike in-page links, metadata must use a pack-relative path with no
    // traversal, even if normalizing the link would stay inside the pack.
    if href.len() > 8192 {
        return None;
    }
    let raw = href.split('#').next()?;
    let path = format::decode(raw)?;
    if !format::safe_path(&path) || !format::html_page(&path) || href.trim() != href {
        return None;
    }
    match DocumentLink::parse(LEGACY, href)? {
        DocumentLink::Offline(target) if target.path() == path => Some(target),
        _ => None,
    }
}

pub(crate) fn validate(bytes: &[u8], pages: &Dir) -> Result<Vec<NavigationNode>> {
    let nodes: Vec<NavigationNode> = serde_json::from_slice(bytes)
        .map_err(|error| invalid(format!("navigation.json: {error}")))?;
    if nodes.is_empty() || nodes.len() > MAX_NODES {
        return Err(invalid(format!(
            "navigation.json must contain 1–{MAX_NODES} nodes"
        )));
    }
    let mut ids = HashMap::new();
    let mut destinations: HashMap<String, HashSet<String>> = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        if !format::label(&node.id, 256) || !format::label(&node.title, 500) {
            return Err(invalid(format!(
                "navigation.json: invalid id or title at node {}",
                i + 1
            )));
        }
        if ids.insert(&node.id, i).is_some() {
            return Err(invalid(format!(
                "navigation.json: duplicate id {:?}",
                node.id
            )));
        }
        if let Some(href) = &node.target {
            let target = target(href).ok_or_else(|| {
                invalid(format!(
                    "navigation.json: invalid local target for {:?}",
                    node.id
                ))
            })?;
            let fragments = destinations.entry(target.path).or_default();
            if let Some(fragment) = target.fragment {
                fragments.insert(fragment);
            }
        }
    }

    // A synthetic root keeps sibling order independent of where parents occur
    // in the flat array. Unreachable nodes necessarily belong to cyclic trees.
    let root = nodes.len();
    let mut children = vec![Vec::new(); root + 1];
    for (i, node) in nodes.iter().enumerate() {
        let parent = match &node.parent {
            None => root,
            Some(id) => *ids.get(id).ok_or_else(|| {
                invalid(format!("navigation.json: unknown parent for {:?}", node.id))
            })?,
        };
        children[parent].push(i);
    }
    let mut stack = vec![(root, 0)];
    let mut ordered = Vec::with_capacity(nodes.len());
    while let Some((i, depth)) = stack.pop() {
        if depth > MAX_LEVELS {
            return Err(invalid("navigation.json: tree exceeds 64 levels"));
        }
        if i != root {
            ordered.push(nodes[i].clone());
        }
        stack.extend(children[i].iter().rev().map(|&child| (child, depth + 1)));
    }
    if ordered.len() != nodes.len() {
        return Err(invalid("navigation.json: parent cycle"));
    }

    // Group requests by page and check the anchors that survive sanitization
    // rather than accepting e.g. a script's id.
    let anchors = Selector::parse("[id],a[name]").unwrap();
    for (path, mut fragments) in destinations {
        if fragments.is_empty() {
            if format::regular(pages, &path)? > format::MAX_HTML {
                return Err(invalid(format!(
                    "navigation.json: HTML page is too large: {path:?}"
                )));
            }
            continue;
        }
        let html = Html::parse_document(&render::metadata(pages, &path)?);
        for anchor in html.select(&anchors) {
            if let Some(id) = anchor.attr("id") {
                fragments.remove(id);
            }
            if let Some(name) = anchor.attr("name") {
                fragments.remove(name);
            }
        }
        if let Some(fragment) = fragments.iter().next() {
            return Err(invalid(format!(
                "navigation.json: missing fragment {fragment:?} in {path:?}"
            )));
        }
    }
    Ok(ordered)
}

/// Old packs used a normal HTML page. As in the original reader, ignore bad
/// links instead of making a previously usable installation fail to open.
pub(crate) fn legacy(pages: &Dir) -> Vec<NavigationNode> {
    let Ok(html) = render::metadata(pages, LEGACY) else {
        return vec![];
    };
    let document = Html::parse_document(&html);
    let headings = Selector::parse("h1,h2,h3,h4,h5,h6").unwrap();
    let links = Selector::parse("a[href]").unwrap();
    let mut parents: Vec<(u8, String)> = vec![];
    let mut nodes = vec![];
    for (i, heading) in document.select(&headings).take(MAX_NODES).enumerate() {
        let level = heading.value().name().as_bytes()[1];
        while parents.last().is_some_and(|(h, _)| *h >= level) {
            parents.pop();
        }
        let Some(link) = heading.select(&links).next() else {
            continue;
        };
        let Some(DocumentLink::Offline(local)) = link
            .attr("href")
            .and_then(|href| DocumentLink::parse(LEGACY, href))
        else {
            continue;
        };
        let title = link
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !format::label(&title, 500)
            || local.path() == LEGACY
            || !format::html_page(local.path())
            || !format::regular(pages, local.path()).is_ok_and(|len| len <= format::MAX_HTML)
        {
            continue;
        }
        let mut href = utf8_percent_encode(local.path(), PATH_ENCODE).to_string();
        if let Some(fragment) = local.fragment() {
            href.push('#');
            href.extend(utf8_percent_encode(fragment, NON_ALPHANUMERIC));
        }
        if href.len() > 8192 {
            continue;
        }
        let id = format!("heading-{i}");
        nodes.push(NavigationNode {
            id: id.clone(),
            parent: parents.last().map(|(_, id)| id.clone()),
            title,
            target: Some(href),
            symbol_id: None,
        });
        parents.push((level, id));
    }
    nodes
}
