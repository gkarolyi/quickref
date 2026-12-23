//! Link destinations for native clients. The passive webview never receives them.
use crate::format;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalTarget {
    pub(crate) path: String,
    pub(crate) fragment: Option<String>,
}

impl LocalTarget {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn fragment(&self) -> Option<&str> {
        self.fragment.as_deref()
    }

    /// Internal reading position, never parsed from a documentation link.
    pub fn symbol_index(number: u32) -> Self {
        Self {
            path: String::new(),
            fragment: Some(number.to_string()),
        }
    }

    pub fn index_number(&self) -> Option<u32> {
        if !self.path.is_empty() {
            return None;
        }
        self.fragment.as_deref()?.parse().ok()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum DocumentLink {
    Offline(LocalTarget),
    External(url::Url),
}

impl DocumentLink {
    /// Interpret a link relative to a page inside an installed docset, not the OS.
    pub fn parse(page: &str, href: &str) -> Option<Self> {
        if href.len() > 8192 || href.contains('\\') || href.chars().any(char::is_control) {
            return None;
        }
        let href = href.trim();
        if href.is_empty() || href.starts_with("//") {
            return None;
        }
        if let Some((scheme, authority)) = href.split_once("://")
            && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        {
            let host = authority.split(['/', '?', '#']).next()?;
            if host.is_empty() || host.contains('@') {
                return None;
            }
            let url = url::Url::parse(href).ok()?;
            return Some(Self::External(url));
        }
        let (path, fragment) = match href.split_once('#') {
            Some((path, fragment)) => {
                let fragment = format::decode(fragment)?;
                if fragment.chars().any(char::is_control) {
                    return None;
                }
                (path, (!fragment.is_empty()).then_some(fragment))
            }
            None => (href, None),
        };
        if path.contains(['?', ':']) || !format::safe_path(page) {
            return None;
        }
        let path = if path.is_empty() {
            page.to_owned()
        } else {
            let (mut parts, path) = if let Some(rooted) = path.strip_prefix('/') {
                (vec![], rooted)
            } else {
                (
                    page.rsplit_once('/').map_or_else(Vec::new, |(dir, _)| {
                        dir.split('/').map(str::to_owned).collect()
                    }),
                    path,
                )
            };
            for raw in path.split('/') {
                let part = format::decode(raw)?;
                match part.as_str() {
                    "." => (),
                    ".." => {
                        parts.pop()?;
                    }
                    _ if !part.contains('/') && format::safe_path(&part) => parts.push(part),
                    _ => return None,
                }
            }
            parts.join("/")
        };
        format::safe_path(&path).then_some(Self::Offline(LocalTarget { path, fragment }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_only_docset_paths_and_absolute_web_urls() {
        for (href, path, fragment) in [
            (
                "#//apple_ref/c/func/Foo",
                "api/page.html",
                Some("//apple_ref/c/func/Foo"),
            ),
            (
                "../guide/a%20b.html#caf%C3%A9",
                "guide/a b.html",
                Some("café"),
            ),
            ("/guide/intro", "guide/intro", None),
            ("#", "api/page.html", None),
        ] {
            assert_eq!(
                DocumentLink::parse("api/page.html", href),
                Some(DocumentLink::Offline(LocalTarget {
                    path: path.into(),
                    fragment: fragment.map(str::to_owned),
                }))
            );
        }
        assert!(
            matches!(DocumentLink::parse("index.html", "HTTPS://example.org/a b?x=1&y=2#part"), Some(DocumentLink::External(url)) if url.as_str() == "https://example.org/a%20b?x=1&y=2#part")
        );
        for href in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "ftp://host/file",
            "//host/page",
            "https:///host",
            "https://user@host/",
            "https://host\\page",
            "ht\ttps://host",
            "../../other.html",
            "/%2e%2e/file",
            "%2fother.html",
            "a%3ab.html",
            "#bad%00anchor",
            "foo?q=1",
        ] {
            assert_eq!(DocumentLink::parse("api/page.html", href), None, "{href}");
        }
    }
}
