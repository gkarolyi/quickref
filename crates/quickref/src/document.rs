//! Turn sanitized HTML into virtualized native blocks and resolve anchor targets.
use super::Result;
use scraper::{ElementRef, Html, Selector};

#[derive(Debug)]
pub struct Block {
    pub tag: String,
    pub text: String,
    pub html: String,
    pub has_links: bool,
    pub links: Vec<(std::ops::Range<usize>, String)>,
    pub language: Option<String>,
}

pub(super) fn parse(html: &str, anchor: &str) -> Result<(Vec<Block>, usize)> {
    let tree = Html::parse_document(html);
    let body = tree
        .select(&Selector::parse("body").unwrap())
        .next()
        .ok_or("Missing document body")?;
    let mut blocks = Vec::new();
    let mut target = anchor.is_empty().then_some(0);
    collect(body, anchor, &mut blocks, &mut target);
    let index = target
        .filter(|i| *i < blocks.len())
        .ok_or_else(|| format!("No visible destination for {anchor}"))?;
    Ok((blocks, index))
}

fn collect(
    node: ElementRef<'_>,
    anchor: &str,
    blocks: &mut Vec<Block>,
    target: &mut Option<usize>,
) {
    let tag = node.value().name();
    let matches = |el: ElementRef<'_>| {
        el.attr("id") == Some(anchor)
            || (el.value().name() == "a" && el.attr("name") == Some(anchor))
    };
    if target.is_none() && matches(node) {
        *target = Some(blocks.len());
    }
    if matches!(
        tag,
        "body"
            | "article"
            | "main"
            | "section"
            | "div"
            | "figure"
            | "header"
            | "footer"
            | "aside"
            | "nav"
            | "dl"
    ) {
        for child in node.children() {
            if let Some(el) = ElementRef::wrap(child) {
                collect(el, anchor, blocks, target);
            } else if let Some(text) = child
                .value()
                .as_text()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                blocks.push(Block {
                    tag: "text".into(),
                    text: text.into(),
                    html: String::new(),
                    has_links: false,
                    links: vec![],
                    language: None,
                });
            }
        }
        return;
    }
    if target.is_none() && node.descendent_elements().any(matches) {
        *target = Some(blocks.len());
    }
    let mut text = String::new();
    let mut links = vec![];
    for child in node.descendants() {
        let Some(part) = child.value().as_text() else {
            continue;
        };
        let start = text.len();
        text.push_str(part);
        if matches!(tag, "pre" | "code")
            && start < text.len()
            && let Some(url) = child
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find_map(|el| el.attr("href"))
        {
            links.push((start..text.len(), url.to_owned()));
        }
    }
    // The core removes external image sources. Never construct a URL from alt text.
    if tag == "img" && node.attr("src").is_none() {
        if let Some(alt) = node.attr("alt").filter(|s| !s.is_empty()) {
            blocks.push(Block {
                tag: "text".into(),
                text: alt.into(),
                html: String::new(),
                has_links: false,
                links: vec![],
                language: None,
            });
        }
        return;
    }
    if text.trim().is_empty()
        && tag != "hr"
        && !node
            .descendent_elements()
            .chain(std::iter::once(node))
            .any(|el| el.value().name() == "img" && el.attr("src").is_some())
    {
        return;
    }
    blocks.push(Block {
        tag: tag.into(),
        links,
        text,
        html: node.html(),
        language: if tag == "pre" {
            node.descendent_elements()
                .filter(|el| el.value().name() == "code")
                .chain(std::iter::once(node))
                .chain(node.ancestors().filter_map(ElementRef::wrap))
                .find_map(|el| el.attr("data-language").map(str::to_owned))
        } else {
            None
        },
        has_links: node
            .descendent_elements()
            .chain(std::iter::once(node))
            .any(|el| el.attr("href").is_some()),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_language_prefers_the_innermost_hint() {
        let (blocks, _) = parse(r#"<div data-language="rust"><pre data-language="js"><code data-language="sh">echo hello</code></pre><pre>fn main() {}</pre></div><pre>plain</pre>"#, "").unwrap();
        assert_eq!(blocks[0].language.as_deref(), Some("sh"));
        assert_eq!(blocks[1].language.as_deref(), Some("rust"));
        assert_eq!(blocks[2].language, None);
    }

    #[test]
    fn wrapper_and_named_anchor_keep_adjacent_content() {
        let html = "<h1>Reference</h1><section id='one'><a name='legacy'></a><h2>API</h2><ul><li>entry</li></ul><table><tr><td>x</td></tr></table></section>";
        for id in ["one", "legacy"] {
            let (blocks, target) = parse(html, id).unwrap();
            assert_eq!(target, 1);
            assert_eq!(blocks[target].text, "API");
            assert_eq!(blocks.len(), 4);
            assert!(blocks[3].html.contains("<td>x</td>"));
        }
        assert!(parse(html, "missing").is_err());
        assert_eq!(parse(html, "").unwrap().1, 0);
    }
}
