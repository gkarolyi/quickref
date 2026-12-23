//! Compile a bounded public static website to a disposable v1 pack. Network access
//! is confined to preview and staging; reading a published snapshot needs none.
mod crawl;
mod extract;
mod go;
mod network;
#[cfg(test)]
mod tests;

use crate::{Library, Manifest, Result, Source, format, invalid};
use network::{Network, Response, safe_url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub url: String,
    pub scope: String,
    pub name: String,
    pub version: String,
    pub id: String,
    pub mode: String,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub pages: usize,
    pub pending: usize,
    pub assets: usize,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub source: Source,
    pub pages: usize,
    pub assets: usize,
    pub symbols: usize,
    pub warnings: Vec<String>,
}

fn check(cancelled: &dyn Fn() -> bool) -> Result<()> {
    if cancelled() {
        Err(invalid("Import cancelled"))
    } else {
        Ok(())
    }
}

fn parse(input: &str) -> Result<Url> {
    let mut url = Url::parse(input.trim()).map_err(|_| invalid("Enter a full HTTPS URL"))?;
    url.set_fragment(None);
    if !safe_url(&url) || url.as_str().len() > 1800 {
        return Err(invalid(
            "Use a public HTTPS URL without credentials, a query or a custom port",
        ));
    }
    Ok(url)
}

fn is_go(url: &Url) -> bool {
    url.host_str() == Some("pkg.go.dev")
}

fn html(response: &Response) -> Result<&str> {
    if !matches!(
        response.content_type.as_str(),
        "text/html" | "application/xhtml+xml"
    ) {
        return Err(invalid("Expected an HTML documentation page"));
    }
    std::str::from_utf8(&response.bytes).map_err(|_| invalid("Expected UTF-8 documentation"))
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

/// Inspect the seed only. Its redirects may establish a new path, never a new origin.
pub fn preview(url: &str, cancelled: &dyn Fn() -> bool) -> Result<Plan> {
    check(cancelled)?;
    let seed = parse(url)?;
    let response = Network::new()?.get(
        &seed,
        format::MAX_HTML as usize,
        &|u| u.origin() == seed.origin(),
        cancelled,
    )?;
    inspect(&response)
}

fn inspect(response: &Response) -> Result<Plan> {
    let url = &response.url;
    let text = html(response)?;
    if is_go(url) {
        return go::plan(url, text);
    }
    let page = extract::extract(url, text)?;
    let host = url.host_str().unwrap_or_default();
    let mut scope = url.clone();
    if host == "vertex.degree" {
        scope.set_path("/");
    } else if url.path().ends_with(".html") || url.path().ends_with(".htm") {
        scope = url.join(".").map_err(|_| invalid("Invalid website root"))?;
    }
    let name = match (host, scope.path()) {
        ("api.rubyonrails.org", "/") => "Ruby on Rails API".to_owned(),
        ("guides.rubyonrails.org", "/") => "Ruby on Rails Guides".to_owned(),
        ("vertex.degree", "/") => "Start Doing Graph Theory".to_owned(),
        ("actualbudget.org", "/docs/") => "Actual Budget".to_owned(),
        _ => page.title,
    };
    let slug: String = host
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(48)
        .collect();
    Ok(Plan {
        url: url.to_string(),
        id: format!("web-{slug}-{}", &digest(scope.as_str().as_bytes())[..12]),
        name,
        scope: scope.to_string(),
        version: page
            .version
            .unwrap_or_else(|| format!("snapshot-{}", &digest(&response.bytes)[..12])),
        mode: "site".into(),
    })
}

fn within(root: &Url, url: &Url) -> bool {
    let prefix = root.path().trim_end_matches('/');
    root.origin() == url.origin()
        && url
            .path()
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Plan {
    /// Switch the Go collection in the preview, keeping any user-edited labels.
    pub fn set_mode(&mut self, mode: &str) -> Result<()> {
        if self.mode == mode {
            return Ok(());
        }
        let (from, to) = match (self.mode.as_str(), mode) {
            ("package", "module") => (&self.url, &self.scope),
            ("module", "package") => (&self.scope, &self.url),
            _ => {
                return Err(invalid(format!(
                    "Cannot change import mode from {} to {mode}.",
                    self.mode
                )));
            }
        };
        let (from, to) = (parse(from)?, parse(to)?);
        if !is_go(&from) || !is_go(&to) || self.scope.starts_with("https://pkg.go.dev/std@") {
            return Err(invalid(
                "Only third-party Go packages support module import",
            ));
        }
        let (old_name, old_id) = go::identity(&from);
        let (new_name, new_id) = go::identity(&to);
        if self.name == old_name {
            self.name = new_name;
        }
        if self.id == old_id {
            self.id = new_id;
        }
        self.mode = mode.to_owned();
        Ok(())
    }

    fn validate(&self) -> Result<(Url, Url, Manifest)> {
        let seed = parse(&self.url)?;
        let root = parse(&self.scope)?;
        if seed.origin() != root.origin()
            || if is_go(&seed) {
                !go::valid_scope(&seed, &root, self)
            } else {
                self.mode != "site" || !within(&root, &seed)
            }
        {
            return Err(invalid(
                "Check the import mode and scope: the start page must be inside this documentation collection",
            ));
        }
        let manifest = Manifest {
            format_version: 1,
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            attribution: format!(
                "Offline snapshot of {}",
                if self.mode == "module" { &root } else { &seed }
            ),
        };
        format::validate_manifest(&manifest)?;
        Ok((seed, root, manifest))
    }
}

/// Stage all content before entering the library's normal pack import transaction.
pub fn install(
    library: &mut Library,
    plan: &Plan,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<Report> {
    install_with_diagnostics(library, plan, progress, cancelled, None)
}

/// Optionally emit a bounded sample of unresolved destinations, without query values.
pub fn install_with_diagnostics(
    library: &mut Library,
    plan: &Plan,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
    diagnostic: Option<&mut dyn FnMut(&str)>,
) -> Result<Report> {
    check(cancelled)?;
    plan.validate()?;
    let mut network = Network::new()?;
    crawl::compile_with_diagnostics(
        library,
        plan,
        progress,
        cancelled,
        &mut |url, limit, allowed| network.get(url, limit, allowed, cancelled),
        diagnostic,
    )
}
