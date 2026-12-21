//! Deliberately small sanitized HTML dialect. Only native readers opt into
//! validated link destinations; the webview still receives passive HTML.
use crate::{DocumentLink, Result, format, invalid};
use base64::{Engine, engine::general_purpose::STANDARD};
use cap_std::fs::Dir;
use ego_tree::NodeRef;
use scraper::{Html, Node};
use std::fmt::Write;

// Scroll the body, not the iframe viewport: WebKit can leave the viewport blank
// after navigating to a deep fragment until the user scrolls.
// Keep the stylesheet hash in tauri.conf.json in sync when changing this CSS.
const HEADER: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<style>
:root{color-scheme:dark;font:16px/1.65 system-ui,sans-serif;color:#e8e9ec;background:#27282a;overflow:hidden}
body{box-sizing:border-box;height:100dvh;overflow:auto;margin:0;padding:24px clamp(20px,5vw,64px) 60vh;overflow-wrap:anywhere}
h1,h2,h3,h4,h5,h6{line-height:1.25;margin:1.3em 0 .5em}
:target{outline:2px solid #2784c9;outline-offset:5px;scroll-margin-top:20px}
pre,code,kbd,samp{font-family:ui-monospace,monospace;background:#80808020;border-radius:5px}
pre{padding:14px;overflow:auto} :not(pre)>code{padding:2px 4px}
img{max-width:100%;height:auto} table{border-collapse:collapse} td,th{border:1px solid #80808060;padding:5px 10px}
blockquote{margin-left:0;padding-left:16px;border-left:3px solid #80808060}
</style></head><body>"#;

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
    native_links: bool,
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
                    // Preserve a single inert language hint, never arbitrary CSS classes.
                    if self.native_links && matches!(tag, "pre" | "code" | "div") {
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
                    if self.native_links
                        && tag == "a"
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

pub(crate) fn page(
    dir: &Dir,
    path: &str,
    fragment: Option<&str>,
    native_links: bool,
) -> Result<String> {
    let bytes = format::read(dir, path, format::MAX_HTML)?;
    let dom = Html::parse_document(&String::from_utf8_lossy(&bytes));
    let mut render = Render {
        out: HEADER.into(),
        dir,
        page: path,
        image_bytes: 2 * 1024 * 1024,
        images: 128,
        native_links,
    };
    render.node(dom.tree.root(), 0)?;
    render.out.push_str("</body></html>");
    let mut url = format!("data:text/html;base64,{}", STANDARD.encode(render.out));
    if let Some(fragment) = fragment {
        url.push('#');
        url.extend(percent_encoding::utf8_percent_encode(
            fragment,
            percent_encoding::NON_ALPHANUMERIC,
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_native_output_carries_validated_links() -> Result<()> {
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
        for native in [false, true] {
            let url = page(&dir, "page.html", None, native)?;
            let bytes = STANDARD
                .decode(url.strip_prefix("data:text/html;base64,").unwrap())
                .unwrap();
            let html = String::from_utf8(bytes).unwrap();
            assert!(
                !html.contains("wrong.example")
                    && !html.contains("call()")
                    && !html.contains("file:")
            );
            assert_eq!(html.contains("data-language=\"python\""), native);
            assert_eq!(html.contains("data-language=\"js\""), native);
            assert!(!html.contains("class=\"other"));
            assert_eq!(html.matches(" href=").count(), if native { 2 } else { 0 });
            assert_eq!(html.contains("href=\"guide.html#part\""), native);
            assert_eq!(
                html.contains("href=\"https://example.org/a%20b?x=1&amp;y=2\""),
                native
            );
        }
        Ok(())
    }
}
