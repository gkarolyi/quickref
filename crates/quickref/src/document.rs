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
    pub inline_code: Vec<std::ops::Range<usize>>,
    pub language: Option<String>,
}

type Anchors = std::collections::HashMap<String, usize>;

#[cfg(test)]
pub(super) fn parse(html: &str, anchor: &str) -> Result<(Vec<Block>, usize)> {
    parse_indexed(html, anchor, &mut Anchors::new())
}

pub(super) fn parse_indexed(
    html: &str,
    anchor: &str,
    anchors: &mut Anchors,
) -> Result<(Vec<Block>, usize)> {
    let tree = Html::parse_document(&crate::math::normalize(html));
    let body = tree
        .select(&Selector::parse("body").unwrap())
        .next()
        .ok_or("Missing document body")?;
    let mut blocks = Vec::new();
    anchors.insert(String::new(), 0);
    collect(body, &mut blocks, anchors);
    let index = anchors
        .get(anchor)
        .copied()
        .filter(|i| *i < blocks.len())
        .ok_or_else(|| format!("No visible destination for {anchor}"))?;
    Ok((blocks, index))
}

fn collect(node: ElementRef<'_>, blocks: &mut Vec<Block>, anchors: &mut Anchors) {
    let tag = node.value().name();
    let mut record = |el: ElementRef<'_>| {
        for key in [
            el.attr("id"),
            (el.value().name() == "a")
                .then(|| el.attr("name"))
                .flatten(),
        ]
        .into_iter()
        .flatten()
        {
            anchors.entry(key.to_owned()).or_insert(blocks.len());
        }
    };
    record(node);
    // An illustrated figure is one list item, including its subfigures and
    // caption. Keep ordinary wrappers around code samples transparent.
    let illustrated = tag == "figure"
        && node
            .descendent_elements()
            .any(|el| el.value().name() == "img")
        && !node.descendants().any(|child| {
            child
                .value()
                .as_text()
                .is_some_and(|text| !text.trim().is_empty())
                && !child
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .any(|el| el.value().name() == "figcaption")
        });
    if !illustrated
        && matches!(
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
        )
    {
        for child in node.children() {
            if let Some(el) = ElementRef::wrap(child) {
                collect(el, blocks, anchors);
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
                    inline_code: vec![],
                    language: None,
                });
            }
        }
        return;
    }
    node.descendent_elements().for_each(record);
    let mut text = String::new();
    let mut links = vec![];
    let mut inline_code = vec![];
    for child in node.descendants() {
        let Some(part) = child.value().as_text() else {
            continue;
        };
        let start = text.len();
        // Source line wraps aren't hard breaks in HTML. Keep the native
        // heading and linked-prose paths consistent with the rich renderer.
        if matches!(
            tag,
            "p" | "dt" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "figcaption"
        ) && part.contains('\n')
        {
            text.push_str(&part.replace('\n', " "));
        } else {
            text.push_str(part);
        }
        if matches!(tag, "p" | "dt")
            && child
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|el| el.value().name() == "code")
        {
            inline_code.push(start..text.len());
        }
        if matches!(tag, "pre" | "code" | "p" | "dt")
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
                inline_code: vec![],
                language: None,
            });
        }
        return;
    }
    if text.trim().is_empty()
        && tag != "hr"
        && !illustrated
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
        inline_code,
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
    fn book_prose_reflows_without_changing_code_or_link_ranges() {
        let (blocks, _) = parse("<h2>The purpose of\nthis chapter</h2><p>See\n<a href='p.html'>Chapter\n2</a></p><pre>x\ny</pre>", "").unwrap();
        assert_eq!(blocks[0].text, "The purpose of this chapter");
        assert_eq!(&blocks[1].text[blocks[1].links[0].0.clone()], "Chapter 2");
        assert_eq!(blocks[2].text, "x\ny");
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

    #[test]
    fn grouped_figures_and_disclosures_keep_internal_destinations() {
        let html = "<h1>Graphs</h1><figure id='graphs'><div><figure id='cube'><img alt='Cube'><figcaption>Q₃</figcaption></figure><figure><img alt='Square'></figure></div><figcaption>Hypercubes</figcaption></figure><details><summary>Why?</summary><p id='answer'>Proof</p></details>";
        let (blocks, target) = parse(html, "cube").unwrap();
        assert_eq!(target, 1);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1].tag, "figure");
        assert!(blocks[1].text.contains("Hypercubes"));
        assert_eq!(blocks[2].tag, "details");
        assert_eq!(parse(html, "answer").unwrap().1, 2);
    }

    #[test]
    fn code_figures_remain_separate_native_code_blocks() {
        let (blocks, _) = parse(
            "<figure><pre>foo</pre><figcaption>Listing 1</figcaption><img alt='Output'></figure>",
            "",
        )
        .unwrap();
        assert_eq!(blocks[0].tag, "pre");
        assert_eq!(blocks[1].tag, "figcaption");
    }
}
