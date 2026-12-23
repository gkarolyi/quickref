//! Select the indexed target before converting to any CLI output format.
use scraper::{ElementRef, Html};
use std::collections::HashSet;

fn heading(el: ElementRef<'_>) -> Option<u8> {
    match el.value().name().as_bytes() {
        [b'h', level @ b'1'..=b'6'] => Some(*level),
        _ => None,
    }
}

fn anchor<'a>(el: ElementRef<'a>) -> Option<&'a str> {
    el.attr("id").or_else(|| el.attr("name"))
}

pub fn select(doc: &quickref_core::Document) -> Option<String> {
    let fragment = doc.fragment.as_deref().filter(|s| !s.is_empty())?;
    let symbol = &doc.linked_symbol.as_ref()?.name;
    // Some docsets put a type and its methods at the same heading depth.
    let members = doc
        .outline
        .iter()
        .zip(&doc.outline_fragments)
        .filter_map(|(hit, id)| {
            let suffix = hit.name.strip_prefix(symbol)?;
            (suffix.starts_with("::") || suffix.starts_with('.') || suffix.starts_with('#'))
                .then_some(id.as_deref()?)
        })
        .collect();
    extract(&doc.html, fragment, &members)
}

fn extract(html: &str, fragment: &str, members: &HashSet<&str>) -> Option<String> {
    let mut dom = Html::parse_fragment(html);
    let mut targets = dom
        .root_element()
        .descendent_elements()
        .filter(|el| anchor(*el) == Some(fragment));
    let target = targets.next()?;
    if targets.next().is_some() {
        return None;
    }
    drop(targets);
    let mut start = std::iter::once(target)
        .chain(target.ancestors().filter_map(ElementRef::wrap))
        .find(|el| heading(*el).is_some() || matches!(el.value().name(), "dt" | "li" | "tr"))
        .unwrap_or(target);
    // Dash and older HTML docs often place an empty named anchor before the title.
    if start.value().name() == "a" && start.text().all(|t| t.trim().is_empty()) {
        start = start
            .next_siblings()
            .find(|n| !n.value().as_text().is_some_and(|t| t.trim().is_empty()))
            .and_then(ElementRef::wrap)?;
    }
    let mut remove = Vec::new();
    let level = heading(start);
    // Do not reduce a wrapped heading to its title when its body is outside the header.
    if level.is_some()
        && let Some(parent) = start.parent().and_then(ElementRef::wrap)
        && parent.value().name() == "header"
    {
        start = parent;
    }
    let following = start.next_siblings();
    if let Some(level) = level {
        let mut boundary = false;
        for node in following {
            if !boundary && let Some(el) = ElementRef::wrap(node) {
                let title = if el.value().name() == "header" {
                    el.child_elements().find(|e| heading(*e).is_some())
                } else {
                    Some(el)
                };
                if let Some(title) = title
                    && let Some(next) = heading(title)
                {
                    let member = std::iter::once(title)
                        .chain(title.descendent_elements())
                        .filter_map(anchor)
                        .any(|id| members.contains(id));
                    boundary = next < level || (next == level && !member);
                }
            }
            if boundary {
                remove.push(node.id());
            }
        }
    } else if start.value().name() == "dt" {
        remove.extend(
            following
                .skip_while(|n| !ElementRef::wrap(*n).is_some_and(|el| el.value().name() == "dt"))
                .map(|n| n.id()),
        );
    } else if matches!(
        start.value().name(),
        "section" | "article" | "li" | "tr" | "dd" | "div"
    ) && start.text().any(|s| !s.trim().is_empty())
    {
        remove.extend(following.map(|n| n.id()));
    } else {
        return None;
    }
    // Retain wrappers (including inherited language hints), not unrelated siblings.
    remove.extend(start.prev_siblings().map(|n| n.id()));
    for parent in start.ancestors() {
        remove.extend(
            parent
                .prev_siblings()
                .chain(parent.next_siblings())
                .map(|n| n.id()),
        );
    }
    for id in remove {
        dom.tree.get_mut(id)?.detach();
    }
    Some(dom.root_element().inner_html())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_keep_subheadings_and_inherited_languages() {
        let html = r#"<h1>Before</h1><div data-language="go"><h2><a name="a"></a>A</h2><pre>x</pre><h3>Example</h3><p>Body</p><h2>B</h2></div><footer>After</footer>"#;
        let part = extract(html, "a", &HashSet::new()).unwrap();
        assert!(part.contains("data-language=\"go\"") && part.contains("Body"));
        assert!(!part.contains("Before") && !part.contains("After") && !part.contains(">B<"));
    }

    #[test]
    fn named_anchors_definitions_and_unreliable_targets() {
        let html = "<a name=x></a> <h2>X</h2><p>Body</p><h1>Next</h1>";
        assert_eq!(
            extract(html, "x", &HashSet::new()).unwrap(),
            "<h2>X</h2><p>Body</p>"
        );
        let html = "<dl><dt id=x>X</dt><dd>One</dd><dd>Two</dd><dt>Y</dt></dl>";
        assert_eq!(
            extract(html, "x", &HashSet::new()).unwrap(),
            "<dl><dt id=\"x\">X</dt><dd>One</dd><dd>Two</dd></dl>"
        );
        for html in [
            "<p>Missing</p>",
            "<p id=x>Inline</p>",
            "<h2 id=x>A</h2><h2 id=x>B</h2>",
        ] {
            assert!(extract(html, "x", &HashSet::new()).is_none());
        }
    }
}
