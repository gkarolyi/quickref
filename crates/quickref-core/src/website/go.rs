//! pkg.go.dev pins std packages at the end of the import path, but third-party
//! packages at the module boundary, e.g. /golang.org/x/net@v0.32.0/html.
use super::{Plan, digest, is_go, safe_url};
use crate::{Result, invalid};
use scraper::{ElementRef, Html, Selector};
use std::collections::HashSet;
use url::Url;

pub(super) fn selector() -> &'static str {
    ".UnitDetails-content, .Documentation-content, .UnitReadme-content, .UnitDirectories"
}

pub(super) fn symbol(el: ElementRef<'_>, page_title: &str) -> Option<(String, String)> {
    let kind = match el.attr("data-kind")? {
        "function" => "Function",
        "method" => "Method",
        "type" => "Type",
        "field" => "Field",
        "constant" => "Constant",
        "variable" => "Variable",
        _ => return None,
    };
    // The id already contains the receiver for methods and fields, without
    // pointer syntax, type arguments, source links or the "added in" label.
    let id = el.attr("id")?;
    let package = page_title.split_whitespace().next()?.rsplit('/').next()?;
    Some((format!("{package}.{id}"), kind.to_owned()))
}

fn current(dom: &Html) -> Option<&str> {
    // The header label abbreviates pseudo-versions. The current breadcrumb
    // contains the full version and, unlike canonical, never points at latest.
    dom.select(&Selector::parse("a[data-test-id=UnitHeader-breadcrumbCurrent]").unwrap())
        .next()?
        .attr("href")
}

fn standard_path(path: &str) -> bool {
    path.trim_start_matches('/')
        .split('/')
        .next()
        .is_some_and(|first| !first.is_empty() && !first.contains('.'))
}

fn pin(path: &str) -> Option<(&str, &str, &str)> {
    let (root, rest) = path.split_once('@')?;
    let (version, suffix) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    if root.len() < 2
        || suffix.contains('@')
        || version.contains("...")
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
    {
        return None;
    }
    let number = if standard_path(root) {
        if !suffix.is_empty() {
            return None;
        }
        version.strip_prefix("go1.")?
    } else {
        version.strip_prefix('v')?
    };
    number
        .starts_with(|c: char| c.is_ascii_digit())
        .then_some((root, version, suffix))
}

pub(super) fn version(dom: &Html) -> Option<String> {
    Some(pin(current(dom)?)?.1.to_owned())
}

fn import_path(url: &Url) -> String {
    let path = url.path().trim_end_matches('/');
    match pin(path) {
        Some((root, _, suffix)) => format!("{root}{suffix}"),
        None => path.to_owned(),
    }
}

pub(super) fn identity(url: &Url) -> (String, String) {
    let path = import_path(url);
    if path == "/std" {
        return ("Go standard library".into(), "go-std".into());
    }
    let name = format!("Go: {}", path.trim_start_matches('/'));
    let slug = crate::remote::devdocs_source_id(&path);
    let id = format!(
        "go-{}-{}",
        &slug[..slug.len().min(60)],
        &digest(path.as_bytes())[..12]
    );
    (name.chars().take(200).collect(), id)
}

pub(super) fn plan(url: &Url, html: &str) -> Result<Plan> {
    let dom = Html::parse_document(html);
    let pinned = current(&dom)
        .and_then(|href| url.join(href).ok())
        .filter(|u| is_go(u) && safe_url(u) && u.fragment().is_none())
        .ok_or_else(|| invalid("Expected a pkg.go.dev package, module or standard library page"))?;
    let (root, version, suffix) =
        pin(pinned.path()).ok_or_else(|| invalid("Missing Go version"))?;
    if import_path(url) != import_path(&pinned)
        || pin(url.path().trim_end_matches('/'))
            .is_some_and(|(_, requested, _)| requested != version)
    {
        return Err(invalid(
            "pkg.go.dev returned a different package or version",
        ));
    }
    let (scope, mode) = if root == "/std" {
        (pinned.clone(), "std")
    } else if version.starts_with("go") {
        let mut std = pinned.clone();
        std.set_path(&format!("/std@{version}"));
        (std, "package")
    } else {
        // A module root can itself export a package. Keep those symbols and
        // offer the entire module by default, even when both chips are shown.
        let mut module = pinned.clone();
        module.set_path(&format!("{root}@{version}"));
        (
            module,
            if suffix.is_empty() {
                "module"
            } else {
                "package"
            },
        )
    };
    let (name, id) = identity(&pinned);
    Ok(Plan {
        url: pinned.to_string(),
        scope: scope.to_string(),
        version: version.to_owned(),
        name,
        id,
        mode: mode.into(),
    })
}

/// Only for looking up links in the captured pages, never for discovery.
pub(super) fn canonical(url: &Url, plan: &Plan) -> Option<Url> {
    let scope = Url::parse(&plan.scope).ok()?;
    let mut target = url.clone();
    if !is_go(&scope) || !safe_url(&target) || target.origin() != scope.origin() {
        return None;
    }
    let (root, version, _) = pin(scope.path())?;
    let path = import_path(url);
    if path.contains('@')
        || pin(url.path().trim_end_matches('/')).is_some_and(|(_, v, _)| v != version)
    {
        return None;
    }
    if root == "/std" {
        if !standard_path(&path) {
            return None;
        }
        target.set_path(&format!("{path}@{version}"));
    } else {
        let suffix = path.strip_prefix(root)?;
        if !suffix.is_empty() && !suffix.starts_with('/') {
            return None;
        }
        target.set_path(&format!("{root}@{version}{suffix}"));
    }
    Some(target)
}

pub(super) fn valid_scope(seed: &Url, scope: &Url, plan: &Plan) -> bool {
    let Some((module, _, "")) = pin(scope.path()) else {
        return false;
    };
    if canonical(seed, plan).as_ref() != Some(seed) {
        return false;
    }
    match plan.mode.as_str() {
        "std" => module == "/std" && seed == scope,
        "package" => module != "/std" || seed != scope,
        "module" => !standard_path(module),
        _ => false,
    }
}

pub(super) fn packages(url: &Url, html: &str) -> Vec<Url> {
    let Some((root, version, "")) = pin(url.path()) else {
        return vec![];
    };
    let dom = Html::parse_document(html);
    let directories = Selector::parse(".UnitDirectories-table a[href]").unwrap();
    let mut seen = HashSet::new();
    dom.select(&directories)
        .filter_map(|a| url.join(a.attr("href")?).ok())
        .filter(|u| {
            // Nested modules are linked without a pin and don't belong to this release.
            is_go(u)
                && safe_url(u)
                && u.origin() == url.origin()
                && u.fragment().is_none()
                && u != url
                && !import_path(u).split('/').any(|s| s == "internal")
                && pin(u.path()).is_some_and(|(module, v, suffix)| {
                    v == version && (root == "/std" || (module == root && !suffix.is_empty()))
                })
                && seen.insert(u.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(path: &str) -> Url {
        Url::parse("https://pkg.go.dev/")
            .unwrap()
            .join(path)
            .unwrap()
    }

    fn breadcrumb(pinned: &str) -> String {
        format!(
            r#"<a href="{pinned}" aria-current="location" data-test-id="UnitHeader-breadcrumbCurrent">package</a>"#
        )
    }

    #[test]
    fn std_is_a_collection_but_net_http_is_a_package() {
        let std = plan(&url("std"), &breadcrumb("/std@go1.23.0")).unwrap();
        assert_eq!(std.mode, "std");
        assert_eq!(std.url, std.scope);
        let http = plan(&url("net/http"), &breadcrumb("/net/http@go1.23.0")).unwrap();
        assert_eq!(http.mode, "package");
        assert_eq!(http.scope, std.scope);
        assert_eq!(http.url, "https://pkg.go.dev/net/http@go1.23.0");
        assert_eq!(
            canonical(&url("net/http#Get"), &std),
            Some(url("net/http@go1.23.0#Get"))
        );
        assert!(canonical(&url("example.org/module"), &std).is_none());
        let dirs = r#"<div class="UnitDirectories"><table class="UnitDirectories-table"><tr><td>
            <a href="/net/http@go1.23.0">http</a><a href="/io@go1.22.0">io</a>
            <a href="/crypto/internal/alias@go1.23.0">alias</a><a href="/fmt@go1.23.0">fmt</a>
            </td></tr></table></div>"#;
        assert_eq!(
            packages(&url(&std.url), dirs),
            [url(&http.url), url("fmt@go1.23.0")]
        );
        assert!(packages(&url(&http.url), dirs).is_empty());
    }

    #[test]
    fn module_and_package_use_the_same_pinned_scope_and_resolve_unversioned_links() {
        let root = "/golang.org/x/net@v0.32.0";
        let module = plan(&url("golang.org/x/net"), &breadcrumb(root)).unwrap();
        assert_eq!(module.mode, "module");
        assert_eq!(module.version, "v0.32.0");
        let html = breadcrumb("/golang.org/x/net@v0.32.0/html");
        // pkg.go.dev also accepts a suffix pin and emits the module pin in its breadcrumb.
        let package = plan(&url("golang.org/x/net/html@v0.32.0"), &html).unwrap();
        assert_eq!(package.mode, "package");
        assert_eq!(package.scope, module.url);
        assert_ne!(package.id, module.id);
        let mut edited = package.clone();
        edited.name = "My networking docs".into();
        edited.set_mode("module").unwrap();
        assert_eq!(edited.id, module.id);
        assert_eq!(edited.name, "My networking docs");
        edited.set_mode("package").unwrap();
        assert_eq!(edited.id, package.id);
        assert_eq!(package.id, identity(&url("golang.org/x/net/html")).1);
        assert_eq!(
            canonical(&url("golang.org/x/net/html"), &module),
            Some(url(&package.url))
        );
        assert!(canonical(&url("golang.org/x/net2/html"), &module).is_none());
        assert!(canonical(&url("golang.org/x/net@v0.31.0/html"), &module).is_none());
        assert!(plan(&url("golang.org/x/net@v0.31.0/html"), &html).is_err());
        assert!(plan(&url("golang.org/x/net/other"), &html).is_err());
        assert!(
            plan(
                &url("golang.org/x/net"),
                &breadcrumb("https://example.org/golang.org/x/net@v0.32.0")
            )
            .is_err()
        );
        assert!(plan(&url("search"), "<title>Search</title>").is_err());
    }

    #[test]
    fn module_directories_skip_nested_modules_duplicates_and_unrelated_links() {
        let html = r#"<div class="UnitDetails-content">
            <div class="UnitReadme-content"><a href="/golang.org/x/net@v0.32.0/doc">README</a></div>
            <div class="UnitDirectories"><table class="UnitDirectories-table"><tr><td>
            <a href="/golang.org/x/net@v0.32.0/html">html</a>
            <a href="/golang.org/x/net@v0.32.0/html">html</a>
            <a href="/golang.org/x/net@v0.32.0/internal/iana">iana</a>
            <a href="/golang.org/x/net/http2/h2demo">h2demo</a><span class="go-Chip">module</span>
            <a href="/golang.org/x/net@v0.31.0/old">old</a>
            <a href="/golang.org/x/nettools@v0.32.0/doc">other</a>
            <a href="//elsewhere.org/golang.org/x/net@v0.32.0/doc">elsewhere</a>
            <a href="/golang.org/x/net@v0.32.0/doc?tab=versions">versions</a>
            <a href="/golang.org/x/net@v0.32.0/html/atom">atom</a>
            </td></tr></table></div></div>"#;
        let content = Html::parse_document(html);
        let body = content
            .select(&Selector::parse(selector()).unwrap())
            .next()
            .unwrap();
        assert!(body.inner_html().contains("README"));
        assert!(body.inner_html().contains("atom"));
        assert_eq!(
            packages(&url("golang.org/x/net@v0.32.0"), html),
            [
                url("golang.org/x/net@v0.32.0/html"),
                url("golang.org/x/net@v0.32.0/html/atom")
            ]
        );
    }

    #[test]
    fn current_breadcrumb_keeps_full_pseudo_version_and_module_root_package() {
        let html = format!(
            r#"{}<h1>chi</h1><span class="go-Chip">package</span><span class="go-Chip">module</span>
            <a aria-label="Version: v5.0.0-...-69e39ba">version</a>"#,
            breadcrumb("/github.com/go-chi/chi/v5@v5.0.0-20211112202133-69e39bad7dc2")
        );
        let module = plan(&url("github.com/go-chi/chi/v5"), &html).unwrap();
        assert_eq!(module.mode, "module");
        assert_eq!(module.version, "v5.0.0-20211112202133-69e39bad7dc2");
        assert_eq!(version(&Html::parse_document(&html)), Some(module.version));
    }

    #[test]
    fn symbols_use_declared_package_and_receiver_not_rendered_signature() {
        let html = r#"<h1 class="UnitHeader-titleHeading">chi</h1>
            <h4 id="Ignored" data-kind="function">Outside documentation</h4>
            <div class="Documentation-content">
            <h3 id="pkg-index">Index</h3>
            <h4 id="NewRouter" data-kind="function">func NewRouter ¶</h4>
            <h4 id="Mux" data-kind="type">type Mux ¶</h4>
            <h4 id="Mux.Get" data-kind="method">func (*Mux) Get ¶ added in v5.0.0</h4>
            <pre><span id="Mux.Middlewares" data-kind="field">Middlewares []Handler</span>
            <span id="Name" data-kind="constant">Name = "chi"</span><span id="Err" data-kind="variable">Err error</span></pre>
            <div id="example" data-kind="example">Example</div></div>"#;
        let page =
            crate::website::extract::extract(&url("github.com/go-chi/chi/v5"), html).unwrap();
        let symbols: Vec<_> = page
            .symbols
            .iter()
            .filter(|(name, _, _)| name.starts_with("chi."))
            .map(|(name, kind, id)| (name.as_str(), kind.as_str(), id.as_str()))
            .collect();
        assert_eq!(
            symbols,
            [
                ("chi.NewRouter", "Function", "NewRouter"),
                ("chi.Mux", "Type", "Mux"),
                ("chi.Mux.Get", "Method", "Mux.Get"),
                ("chi.Mux.Middlewares", "Field", "Mux.Middlewares"),
                ("chi.Name", "Constant", "Name"),
                ("chi.Err", "Variable", "Err"),
            ]
        );
    }
}
