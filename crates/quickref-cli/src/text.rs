use ego_tree::iter::Edge;
use quickref_core::notation;
use scraper::{Html, Node};

// Catalog metadata, page contents and errors can all contain terminal escapes.
pub fn terminal(mut text: String) -> String {
    text.retain(|c| !c.is_control() || matches!(c, '\n' | '\t'));
    text
}

/// Render core's sanitized HTML, preserving code whitespace and inline boundaries.
pub fn page(html: &str) -> String {
    let dom = Html::parse_fragment(html);
    let mut out = String::new();
    let mut pre = false;
    let mut space = false;
    for edge in dom.tree.root().traverse() {
        let (node, open) = match edge {
            Edge::Open(node) => (node, true),
            Edge::Close(node) => (node, false),
        };
        let formula;
        let inline = match node.value() {
            Node::Text(text) if open => {
                let parent = node.parent().and_then(|p| p.value().as_element());
                if !pre
                    && parent.is_some_and(|el| {
                        el.name() == "span"
                            && matches!(el.attr("data-math"), Some("inline" | "display"))
                    })
                {
                    formula = notation::plain(notation::strip_delimiters(&text.text));
                    Some(formula.as_str())
                } else {
                    Some(text.text.as_ref())
                }
            }
            Node::Element(el) if open && el.name() == "img" => el.attr("alt"),
            _ => None,
        };
        if let Some(text) = inline {
            if pre {
                out.push_str(text);
                continue;
            }
            for c in text.chars() {
                if c.is_whitespace() {
                    space = true;
                } else {
                    if space && !out.is_empty() && !out.ends_with(['\n', ' ', '\t']) {
                        out.push(' ');
                    }
                    out.push(c);
                    space = false;
                }
            }
        } else if let Node::Element(el) = node.value() {
            let tag = match el.name() {
                "span" if !pre && el.attr("data-math") == Some("display") => "div",
                tag => tag,
            };
            match tag {
                "td" | "th" if open && !out.ends_with('\n') && !out.is_empty() => out.push('\t'),
                "p" | "div" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "br" | "hr"
                | "li" | "tr" | "dt" | "dd" | "blockquote" | "section" | "article" | "figure"
                | "figcaption" | "caption" | "header" | "footer" | "aside" | "main" | "nav" => {
                    if el.name() == "pre" {
                        pre = open;
                    }
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    if open && el.name() == "li" {
                        out.push_str("- ");
                    }
                    space = false;
                }
                _ => {}
            }
        }
    }
    terminal(out.trim_end().to_owned())
}

/// Convert only core-sanitized HTML. Core retains language hints as data-language
/// rather than CSS classes, so annotate htmd's collision-safe fences ourselves.
pub fn markdown(html: &str, source: &str, id: &str) -> std::io::Result<String> {
    use htmd::{
        HtmlToMarkdown,
        element_handler::{Element, Handlers},
        options::{NestingDepthLimit, Options},
    };
    use quickref_core::syntax::{language, source_language};
    let default = source_language(source, id);
    let converter = HtmlToMarkdown::builder()
        .options(Options {
            bare_pre_as_code_block: true,
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            nesting_depth_limit: NestingDepthLimit::Error(256),
            ..Default::default()
        })
        .add_handler(vec!["pre"], move |handlers: &dyn Handlers, el: &Element| {
            let mut block = handlers.fallback(el)?;
            let hint = el
                .node
                .find(|n| n.tag_name() == Some("code") && n.attr("data-language").is_some())
                .and_then(|n| n.attr("data-language").map(|s| s.to_string()))
                .or_else(|| el.node.attr("data-language").map(|s| s.to_string()))
                .or_else(|| {
                    std::iter::successors(el.node.parent(), |n| n.parent())
                        .find_map(|n| n.attr("data-language").map(|s| s.to_string()))
                });
            let lang = hint
                .as_deref()
                .map(|s| language(s).unwrap_or(s))
                .or(default);
            let start = block.content.trim_start();
            let after = start.trim_start_matches('`');
            if let Some(lang) = lang
                && start.starts_with("```")
                && after.starts_with('\n')
            {
                block
                    .content
                    .insert_str(block.content.len() - after.len(), lang);
            }
            Some(block)
        })
        // Embedded images can dwarf the documentation. Keep only their description.
        .add_handler(vec!["img"], |_: &dyn Handlers, el: &Element| {
            let mut alt = String::new();
            for c in el.node.attr("alt")?.chars() {
                if c.is_ascii_punctuation() {
                    alt.push('\\');
                }
                alt.push(if c.is_whitespace() { ' ' } else { c });
            }
            Some(alt.into())
        })
        .build();
    converter.convert(html).map(terminal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_fences_respect_the_nearest_hint_and_literal_backticks() {
        let html = r#"<div data-language="py"><pre data-language="js"><code data-language="sh">echo ok</code></pre><pre>  x = 1</pre></div><pre data-language="lua">print('```')</pre>"#;
        assert_eq!(
            markdown(html, "Rust", "rust").unwrap(),
            "```bash\necho ok\n```\n\n```python\n  x = 1\n```\n\n````lua\nprint('```')\n````"
        );
        assert_eq!(
            markdown("<pre>plain</pre>", "Sample", "sample").unwrap(),
            "```\nplain\n```"
        );
    }

    #[test]
    fn markdown_omits_embedded_images_and_terminal_escapes() {
        let html = "<p>Press <img src='data:image/png;base64,AAAA' alt='Enter'>.\x1b[31m</p>";
        let md = markdown(html, "Sample", "sample").unwrap();
        assert!(md.starts_with("Press Enter."));
        assert!(!md.contains("base64") && !md.contains('\x1b'));
    }

    #[test]
    fn image_alt_text_obeys_inline_whitespace() {
        assert_eq!(page(r#"Press <img alt="Enter">."#), "Press Enter.");
        assert_eq!(page(r#"<img alt="Go   back"> now"#), "Go back now");
        assert_eq!(page(r#"a <img alt="">b"#), "a b");
    }

    #[test]
    fn only_marked_math_is_converted_and_display_math_gets_its_own_line() {
        let html = r#"<p>See <span data-math="inline">\(Q_n\)</span>.
            <span data-math="display">\[\delta(G) \le \frac n2\]</span>Then
            <code>\(Q_n\)</code> and <span>\(x_1\)</span>.</p>"#;
        assert_eq!(
            page(html),
            "See Qₙ.\nδ(G) ≤ n/2\nThen \\(Q_n\\) and \\(x_1\\)."
        );
    }

    #[test]
    fn plain_text_keeps_inline_boundaries_code_and_cells_without_terminal_escapes() {
        let html = "<p>Open   <a>file</a>.<br>Returns <code>Vec&lt;T&gt;</code>.</p>\
                    <pre><code>  first\n\tsecond</code></pre>\
                    <table><tr><th>Name</th><th>Type</th></tr><tr><td>n</td><td>int</td></tr></table>\
                    <ul><li>Done\x1b[0m</li></ul>";
        assert_eq!(
            page(html),
            "Open file.\nReturns Vec<T>.\n  first\n\tsecond\nName\tType\nn\tint\n- Done[0m"
        );
    }
}
