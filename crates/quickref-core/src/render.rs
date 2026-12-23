//! Rebuild imported pages as a small sanitized HTML dialect for the native reader.
use crate::{DocumentLink, Result, format, invalid};
use base64::{Engine, engine::general_purpose::STANDARD};
use cap_std::fs::Dir;
use ego_tree::NodeRef;
use scraper::{Html, Node};
use std::fmt::Write;

fn escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

/// Pandoc stores TeX as text inside a span. Keep only its layout, never the CSS.
pub(crate) fn math_mode(el: &scraper::node::Element) -> Option<&str> {
    if el.name() != "span" {
        return None;
    }
    if let Some(mode @ ("inline" | "display")) = el.attr("data-math") {
        return Some(mode);
    }
    if !el.classes().any(|class| class == "math") {
        return None;
    }
    el.classes()
        .find(|class| matches!(*class, "inline" | "display"))
}

fn image_path(page: &str, raw: &str) -> Option<String> {
    if raw.contains(['?', '#']) || raw.len() > 4096 {
        return None;
    }
    let decoded = format::decode(raw)?;
    let mut segments = page
        .rsplit_once('/')
        .map_or_else(Vec::new, |(dir, _)| dir.split('/').collect());
    for segment in decoded.split('/') {
        match segment {
            "" => return None,
            "." => (),
            ".." => {
                segments.pop()?;
            }
            value => segments.push(value),
        }
    }
    let path = segments.join("/");
    format::safe_path(&path).then_some(path)
}

struct Render<'a> {
    out: String,
    dir: &'a Dir,
    page: &'a str,
    image_bytes: u64,
    images: usize,
}

impl Render<'_> {
    fn image(&mut self, raw: &str) {
        if self.image_bytes == 0 || self.images == 0 {
            return;
        }
        self.images -= 1;
        let Some(path) = image_path(self.page, raw) else {
            return;
        };
        let Ok(bytes) = format::read(self.dir, &path, self.image_bytes.min(1024 * 1024)) else {
            return;
        };
        let mime = match bytes.as_slice() {
            _ if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
            _ if bytes.starts_with(b"\xff\xd8\xff") => "image/jpeg",
            _ if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => "image/gif",
            _ if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "image/webp",
            _ => return,
        };
        self.image_bytes -= bytes.len() as u64;
        let _ = write!(
            self.out,
            " src=\"data:{mime};base64,{}\"",
            STANDARD.encode(bytes)
        );
    }

    fn node(&mut self, node: NodeRef<'_, Node>, depth: usize) -> Result<()> {
        if self.out.len() > 12 * 1024 * 1024 || depth > 256 {
            return Err(invalid(
                "HTML page is too large or too deeply nested to display",
            ));
        }
        let (tag, void) = match node.value() {
            Node::Text(text) => {
                escaped(&mut self.out, text);
                return Ok(());
            }
            Node::Element(el) => {
                let tag = el.name();
                let tag =
                    match tag {
                        "head" | "script" | "style" | "template" | "iframe" | "frame"
                        | "object" | "embed" | "svg" | "math" | "button" | "select"
                        | "textarea" | "noscript" => return Ok(()),
                        "a" | "abbr" | "article" | "aside" | "b" | "blockquote" | "caption"
                        | "cite" | "code" | "dd" | "div" | "dl" | "dt" | "em" | "figcaption"
                        | "figure" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                        | "header" | "i" | "kbd" | "li" | "main" | "mark" | "nav" | "ol" | "p"
                        | "pre" | "s" | "samp" | "section" | "small" | "span" | "strong"
                        | "sub" | "sup" | "table" | "tbody" | "td" | "th" | "thead" | "tfoot"
                        | "tr" | "ul" | "var" => Some(tag),
                        "details" | "summary" => Some(tag),
                        "br" | "hr" | "img" | "wbr" => Some(tag),
                        // Keep anchors attached to wrappers not in the allowlist.
                        _ if el.attr("id").is_some() => Some("div"),
                        _ => None,
                    };
                if let Some(tag) = tag {
                    let _ = write!(self.out, "<{tag}");
                    let attrs: &[&str] = match tag {
                        "a" => &["id", "name", "title"],
                        "img" => &["id", "alt", "title"],
                        "td" | "th" => &["id", "colspan", "rowspan"],
                        _ => &["id", "title"],
                    };
                    for attr in attrs {
                        if let Some(value) = el.attr(attr).filter(|s| s.len() <= 8192) {
                            let _ = write!(self.out, " {attr}=\"");
                            escaped(&mut self.out, value);
                            self.out.push('"');
                        }
                    }
                    if let Some(mode) = math_mode(el) {
                        let _ = write!(self.out, " data-math=\"{mode}\"");
                    }
                    // Preserve a single inert language hint, never arbitrary CSS classes.
                    if matches!(tag, "pre" | "code" | "div") {
                        let hint = el
                            .attr("data-language")
                            .or_else(|| el.attr("data-lang"))
                            .or_else(|| {
                                el.attr("class")?
                                    .split_ascii_whitespace()
                                    .find_map(|class| {
                                        class
                                            .strip_prefix("language-")
                                            .or_else(|| class.strip_prefix("lang-"))
                                            .or_else(|| class.strip_prefix("highlight-source-"))
                                    })
                            });
                        if let Some(lang) = hint.filter(|s| {
                            (1..=40).contains(&s.len())
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"_+-#.".contains(&b))
                        }) {
                            let _ = write!(self.out, " data-language=\"{lang}\"");
                        }
                    }
                    if tag == "a"
                        && let Some(href) = el.attr("href")
                        && let Some(link) = DocumentLink::parse(self.page, href)
                    {
                        self.out.push_str(" href=\"");
                        match link {
                            DocumentLink::Offline(_) => escaped(&mut self.out, href.trim()),
                            DocumentLink::External(url) => escaped(&mut self.out, url.as_str()),
                        }
                        self.out.push('"');
                    }
                    if tag == "img"
                        && let Some(src) = el.attr("src")
                    {
                        self.image(src);
                    }
                    self.out.push('>');
                }
                (tag, matches!(tag, Some("br" | "hr" | "img" | "wbr")))
            }
            Node::Document | Node::Fragment => (None, false),
            _ => return Ok(()),
        };
        if !void {
            for child in node.children() {
                self.node(child, depth + 1)?;
            }
            if let Some(tag) = tag {
                let _ = write!(self.out, "</{tag}>");
            }
        }
        Ok(())
    }
}

pub(crate) fn page(dir: &Dir, path: &str) -> Result<String> {
    render(dir, path, 2 * 1024 * 1024)
}

/// Navigation needs the reader's surviving anchors and links, not the bytes
/// of every image referenced by potentially thousands of indexed pages.
pub(crate) fn metadata(dir: &Dir, path: &str) -> Result<String> {
    render(dir, path, 0)
}

fn render(dir: &Dir, path: &str, image_bytes: u64) -> Result<String> {
    let bytes = format::read(dir, path, format::MAX_HTML)?;
    let dom = Html::parse_document(&String::from_utf8_lossy(&bytes));
    let mut render = Render {
        out: String::new(),
        dir,
        page: path,
        image_bytes,
        images: 128,
    };
    render.node(dom.tree.root(), 0)?;
    Ok(render.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_links_images_and_language_hints() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let dir = Dir::open_ambient_dir(temp.path(), cap_std::ambient_authority()).unwrap();
        dir.write(
            "page.html",
            r#"
            <base href="https://wrong.example/">
            <p><a href="guide.html#part" onclick="call()">Guide</a>
            <a href="https://example.org/a b?x=1&amp;y=2">Website</a>
            <a href="javascript:call()">Script</a>
            <a href="file:///local" data-href="https://wrong.example/">File</a>
            <img src="https://wrong.example/image.png"></p>
            <pre class="other language-python"><code data-lang="js">x</code></pre>
            <pre data-language="bad&quot; onclick=call()">y</pre>
        "#,
        )
        .unwrap();
        let html = page(&dir, "page.html")?;
        assert!(
            !html.contains("wrong.example") && !html.contains("call()") && !html.contains("file:")
        );
        assert!(html.contains("data-language=\"python\""));
        assert!(html.contains("data-language=\"js\""));
        assert!(!html.contains("class=\"other"));
        assert_eq!(html.matches(" href=").count(), 2);
        assert!(html.contains("href=\"guide.html#part\""));
        assert!(html.contains("href=\"https://example.org/a%20b?x=1&amp;y=2\""));
        Ok(())
    }
}
