//! Breadth-first discovery and two-pass linking. Keep one page DOM in memory;
//! never turn a remote pathname into a local filename.
mod navigation;

use super::{
    Plan, Progress, Report, Response, check, digest, extract, go, html, is_go, safe_url, within,
};
use crate::{
    Library, Result, at,
    format::{self, Symbol},
    invalid,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::Path,
};
use url::Url;

const MAX_PAGES: usize = 2500;
const MAX_DEPTH: usize = 16;
const MAX_IMAGES: usize = 4096;
const MAX_ANCHOR_BYTES: usize = 32 << 20;
type Fetch<'a> = dyn FnMut(&Url, usize, &dyn Fn(&Url) -> bool) -> Result<Response> + 'a;

fn bare(url: &Url) -> Url {
    let mut u = url.clone();
    u.set_fragment(None);
    u
}

fn candidate(root: &Url, url: &Url) -> bool {
    if !within(root, url) || !safe_url(url) || url.as_str().len() > 2048 {
        return false;
    }
    let path = url.path();
    if root.host_str() == Some("guides.rubyonrails.org") {
        return path
            .strip_prefix(root.path())
            .is_some_and(|p| !p.trim_start_matches('/').contains('/'));
    }
    if root.host_str() == Some("api.rubyonrails.org") && root.path() == "/" {
        return path == "/"
            || path == "/index.html"
            || path.starts_with("/classes/")
            || path.starts_with("/files/");
    }
    let ext = path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(
        ext.as_str(),
        "css"
            | "js"
            | "xml"
            | "txt"
            | "md"
            | "json"
            | "pdf"
            | "png"
            | "gif"
            | "svg"
            | "jpg"
            | "jpeg"
            | "webp"
            | "zip"
            | "gz"
            | "ico"
            | "mp4"
            | "webm"
            | "woff"
            | "woff2"
    )
}

// Only inspect known publisher data. Never execute the Rails JS assignment.
fn inventory(root: &Url, fetch: &mut Fetch<'_>) -> Result<Vec<Url>> {
    let (path, rails) = match (root.host_str(), root.path()) {
        (Some("api.rubyonrails.org"), "/") => ("/js/search_index.js", true),
        (Some("actualbudget.org"), "/docs/" | "/docs") => ("/sitemap.xml", false),
        _ => return Ok(vec![]),
    };
    let url = root.join(path).unwrap();
    let response = fetch(&url, 4 << 20, &|u| *u == url)?;
    let text =
        std::str::from_utf8(&response.bytes).map_err(|_| invalid("Invalid inventory text"))?;
    let mut links = vec![];
    if rails {
        let json = text
            .trim()
            .strip_prefix("var search_data = ")
            .unwrap_or("")
            .trim_end_matches(';');
        let data: serde_json::Value =
            serde_json::from_str(json).map_err(|_| invalid("Unexpected Rails index format"))?;
        if let Some(info) = data["index"]["info"].as_array() {
            for row in info {
                if let Some(path) = row.get(2).and_then(|v| v.as_str())
                    && let Ok(link) = root.join(path)
                {
                    links.push(bare(&link));
                }
            }
        }
    } else {
        // This publisher emits a plain urlset with one absolute URL per loc.
        for chunk in text.split("<loc>").skip(1) {
            if let Some((value, _)) = chunk.split_once("</loc>")
                && let Ok(link) = Url::parse(value.trim())
            {
                links.push(link);
            }
        }
    }
    links.retain(|link| candidate(root, link));
    if links.is_empty() {
        return Err(invalid(
            "No in-scope documentation found in publisher inventory",
        ));
    }
    Ok(links)
}

#[derive(Default)]
struct Warnings {
    items: Vec<String>,
    more: usize,
}
impl Warnings {
    fn add(&mut self, message: String) {
        if self.items.len() < 100 {
            self.items.push(message.chars().take(512).collect());
        } else {
            self.more += 1;
        }
    }
    fn finish(mut self) -> Vec<String> {
        if self.more > 0 {
            self.items
                .push(format!("{} additional omissions", self.more));
        }
        self.items
    }
}

struct Saved {
    url: Url,
    path: String,
    anchors: HashSet<String>,
}

#[derive(Default)]
struct Snapshot {
    pages: Vec<Saved>,
    aliases: HashMap<Url, usize>,
    assets: HashMap<Url, String>,
    warnings: Warnings,
}

enum Missing {
    Fragment,
    Target,
}

impl Snapshot {
    fn resolve(&self, url: &Url, plan: &Plan, root: &Url) -> std::result::Result<String, Missing> {
        let raw = bare(url);
        if let Some(asset) = self.assets.get(&raw) {
            return Ok(asset.clone());
        }
        let normalized = if is_go(root) {
            go::canonical(&raw, plan)
        } else {
            None
        };
        if let Some(index) = self
            .aliases
            .get(&raw)
            .or_else(|| self.aliases.get(normalized.as_ref()?))
        {
            let page = &self.pages[*index];
            let Some(fragment) = url.fragment().filter(|s| !s.is_empty()) else {
                return Ok(page.path.clone());
            };
            let id = format::decode(fragment).ok_or(Missing::Fragment)?;
            if !page.anchors.contains(&id) {
                return Err(Missing::Fragment);
            }
            return Ok(target(&page.path, &id));
        }
        // Report missing internal targets even when a browser fallback is possible.
        if (!is_go(root) && within(root, url)) || (plan.mode != "package" && normalized.is_some()) {
            return Err(Missing::Target);
        }
        match crate::DocumentLink::parse("index.html", url.as_str()) {
            Some(crate::DocumentLink::External(u)) => Ok(u.into()),
            _ => Err(Missing::Target),
        }
    }
}

fn target(path: &str, id: &str) -> String {
    if id.is_empty() {
        path.into()
    } else {
        format!("{path}#{}", utf8_percent_encode(id, NON_ALPHANUMERIC))
    }
}

fn save_asset(bytes: &[u8], dir: &Path) -> Result<String> {
    let ext = match imagesize::image_type(bytes) {
        Ok(imagesize::ImageType::Png) => "png",
        Ok(imagesize::ImageType::Jpeg) => "jpg",
        Ok(imagesize::ImageType::Webp) => "webp",
        _ => return Err(invalid("Unsupported image format")),
    };
    let size = imagesize::blob_size(bytes).map_err(|_| invalid("Invalid image"))?;
    if !(1..=16_000_000).contains(&size.width.saturating_mul(size.height)) {
        return Err(invalid("Image dimensions exceed limit"));
    }
    let name = format!("{}.{}", digest(bytes), ext);
    let dest = dir.join(&name);
    if !dest.exists() {
        at(&dest, fs::write(&dest, bytes))?;
    }
    Ok(name)
}

#[cfg(test)]
pub(super) fn compile(
    library: &mut Library,
    plan: &Plan,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
    fetch: &mut Fetch<'_>,
) -> Result<Report> {
    compile_with_diagnostics(library, plan, progress, cancelled, fetch, None)
}

pub(super) fn compile_with_diagnostics(
    library: &mut Library,
    plan: &Plan,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
    fetch: &mut Fetch<'_>,
    diagnostic: Option<&mut dyn FnMut(&str)>,
) -> Result<Report> {
    let (seed, root, manifest) = plan.validate()?;
    if library
        .sources()?
        .iter()
        .any(|s| s.id == manifest.id && s.version == manifest.version)
    {
        return Err(invalid(
            "This source and version are already installed. Choose a different snapshot version.",
        ));
    }
    let start = if plan.mode == "module" {
        root.clone()
    } else {
        seed
    };
    let temp = at("website staging", tempfile::tempdir())?;
    let stage = temp.path();
    let pages = stage.join("pages");
    at(&pages, fs::create_dir(&pages))?;
    let mut snapshot = Snapshot::default();
    let images = discover(
        &mut snapshot,
        stage,
        plan,
        (start.clone(), root.clone()),
        progress,
        cancelled,
        fetch,
    )?;
    localize(
        &mut snapshot,
        &pages,
        &root,
        images,
        progress,
        cancelled,
        fetch,
    )?;
    let symbols = link(&mut snapshot, stage, &root, plan, cancelled, diagnostic)?;
    for (file, bytes) in [
        ("manifest.json", serde_json::to_vec(&manifest)),
        ("symbols.json", serde_json::to_vec(&symbols)),
    ] {
        let path = stage.join(file);
        at(
            &path,
            fs::write(&path, bytes.map_err(|e| invalid(e.to_string()))?),
        )?;
    }
    check(cancelled)?;
    progress(Progress {
        pages: snapshot.pages.len(),
        pending: 0,
        assets: snapshot.assets.len(),
        url: start.to_string(),
    });
    check(cancelled)?;
    let source = library.import(stage)?;
    Ok(Report {
        source,
        pages: snapshot.pages.len(),
        assets: snapshot.assets.len(),
        symbols: symbols.len(),
        warnings: snapshot.warnings.finish(),
    })
}

fn discover(
    snapshot: &mut Snapshot,
    stage: &Path,
    plan: &Plan,
    (start, root): (Url, Url),
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
    fetch: &mut Fetch<'_>,
) -> Result<HashSet<Url>> {
    let mut queue = VecDeque::from([(start.clone(), 0)]);
    let mut seen = HashSet::from([start.clone()]);
    let mut images = HashSet::new();
    let mut anchor_bytes = 0usize;
    let mut consecutive_errors = 0;
    let mut release = None;
    let mut redirects = Vec::new();
    while let Some((url, depth)) = queue.pop_front() {
        check(cancelled)?;
        if snapshot.aliases.contains_key(&url) {
            continue;
        }
        progress(Progress {
            pages: snapshot.pages.len(),
            pending: queue.len() + 1,
            assets: snapshot.assets.len(),
            url: url.to_string(),
        });
        let allowed = |u: &Url| {
            if is_go(&root) {
                u == &url
            } else {
                candidate(&root, u)
            }
        };
        let result = fetch(&url, format::MAX_HTML as usize, &allowed).and_then(|r| {
            let text = html(&r)?;
            if is_go(&root) && go::plan(&r.url, text)?.url != url.as_str() {
                return Err(invalid("Unexpected Go package or release"));
            }
            if !snapshot.pages.is_empty()
                && !is_go(&root)
                && let Some(dest) = extract::static_redirect(&r.url, text).filter(&allowed)
            {
                let mut aliases = r.aliases;
                aliases.extend([url.clone(), r.url]);
                redirects.push((aliases, dest));
                return Ok(None);
            }
            let page = extract::extract(&r.url, text)?;
            Ok(Some((r, page)))
        });
        let (response, page) = match result {
            Ok(None) => continue,
            Ok(Some(pair)) => {
                consecutive_errors = 0;
                pair
            }
            Err(e) => {
                check(cancelled)?;
                consecutive_errors += 1;
                if snapshot.pages.is_empty()
                    || matches!(e, crate::Error::CrawlStopped(_))
                    || (consecutive_errors >= 10 && matches!(e, crate::Error::Network(_)))
                {
                    return Err(e);
                }
                snapshot.warnings.add(format!("{url}: {e}"));
                continue;
            }
        };
        let n = snapshot.pages.len();
        if n == 0 {
            release = page.version.clone();
        }
        if let (Some(expected), Some(version)) = (&release, &page.version)
            && expected != version
        {
            snapshot.warnings.add(format!(
                "Skipped {url}: version {version} differs from {expected}"
            ));
            continue;
        }
        let index = *snapshot.aliases.get(&response.url).unwrap_or(&n);
        for alias in response.aliases.iter().chain([&url, &response.url]) {
            snapshot.aliases.insert(alias.clone(), index);
        }
        if index != n {
            continue;
        }
        if n == 0
            && response.url.path() == "/"
            && matches!(
                root.host_str(),
                Some("guides.rubyonrails.org" | "api.rubyonrails.org" | "vertex.degree")
            )
        {
            snapshot
                .aliases
                .insert(root.join("/index.html").unwrap(), 0);
        }
        let path = if n == 0 {
            "index.html".to_owned()
        } else {
            format!("p{n}.html")
        };
        let raw = stage.join(&path);
        at(&raw, fs::write(&raw, &response.bytes))?;
        // Rails links to source-file listings that aren't published at the
        // API origin. Follow its class/method inventory, not those redirects.
        let rails_index = root.host_str() == Some("api.rubyonrails.org") && root.path() == "/";
        let mut links = if is_go(&root) {
            if n == 0 && plan.mode != "package" {
                go::packages(&response.url, html(&response)?)
            } else {
                vec![]
            }
        } else if rails_index {
            vec![]
        } else {
            page.links
        };
        if n == 0 && !is_go(&root) {
            match inventory(&root, fetch) {
                Ok(extra) => links.extend(extra),
                Err(e) if rails_index || matches!(e, crate::Error::CrawlStopped(_)) => {
                    return Err(e);
                }
                Err(e) => snapshot.warnings.add(format!("Publisher inventory: {e}")),
            }
        }
        for mut link in links {
            link.set_fragment(None);
            if is_go(&root) {
                if !safe_url(&link) || link.origin() != root.origin() {
                    continue;
                }
            } else if !candidate(&root, &link) {
                continue;
            }
            if seen.contains(&link) || snapshot.aliases.contains_key(&link) {
                continue;
            }
            if seen.len() >= MAX_PAGES || depth >= MAX_DEPTH {
                snapshot
                    .warnings
                    .add("Page or depth limit reached; not all linked pages imported".into());
                break;
            }
            seen.insert(link.clone());
            queue.push_back((link, depth + 1));
        }
        for image in page.images {
            if images.len() >= MAX_IMAGES {
                snapshot.warnings.add("Image limit reached".into());
                break;
            }
            if image.as_str().len() <= 2048 {
                images.insert(bare(&image));
            } else {
                snapshot.warnings.add("Skipped oversized image URL".into());
            }
        }
        anchor_bytes += page.anchors.iter().map(|s| s.len() + 48).sum::<usize>();
        if anchor_bytes > MAX_ANCHOR_BYTES {
            return Err(invalid("Too many website anchors"));
        }
        snapshot.pages.push(Saved {
            url: response.url,
            path,
            anchors: page.anchors,
        });
    }
    // Stubs never expand the crawl. Resolve only to independently captured
    // pages, after HTTP aliases and release checks, independent of queue order.
    let resolved: Vec<_> = redirects
        .into_iter()
        .map(|(aliases, dest)| {
            let index = snapshot.aliases.get(&dest).copied();
            (aliases, dest, index)
        })
        .collect();
    for (aliases, dest, index) in resolved {
        if let Some(index) = index {
            for alias in aliases {
                snapshot.aliases.entry(alias).or_insert(index);
            }
        } else {
            snapshot.warnings.add(format!(
                "{}: Static redirect target not imported: {dest}",
                aliases[0]
            ));
        }
    }
    Ok(images)
}

fn localize(
    snapshot: &mut Snapshot,
    pages: &Path,
    root: &Url,
    images: HashSet<Url>,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
    fetch: &mut Fetch<'_>,
) -> Result<()> {
    let mut images: Vec<_> = images.into_iter().collect();
    images.sort();
    for (i, url) in images.iter().enumerate() {
        check(cancelled)?;
        let allowed = |u: &Url| u.origin() == root.origin() && safe_url(u);
        if !allowed(url) {
            snapshot
                .warnings
                .add(format!("Skipped external or unsupported image: {url}"));
            continue;
        }
        progress(Progress {
            pages: snapshot.pages.len(),
            pending: images.len() - i,
            assets: snapshot.assets.len(),
            url: url.to_string(),
        });
        match fetch(url, 1 << 20, &allowed).and_then(|r| save_asset(&r.bytes, pages)) {
            Ok(path) => {
                snapshot.assets.insert(url.clone(), path);
            }
            Err(e @ crate::Error::CrawlStopped(_)) => return Err(e),
            Err(e) => snapshot.warnings.add(format!("{url}: {e}")),
        }
    }
    Ok(())
}

fn link(
    snapshot: &mut Snapshot,
    stage: &Path,
    root: &Url,
    plan: &Plan,
    cancelled: &dyn Fn() -> bool,
    mut diagnostic: Option<&mut dyn FnMut(&str)>,
) -> Result<Vec<Symbol>> {
    let pages = stage.join("pages");
    let mut symbols = vec![];
    let mut contents = navigation::Contents::default();
    let mut symbol_bytes = 0;
    let mut remaining = 512;
    for saved in &snapshot.pages {
        check(cancelled)?;
        let raw = stage.join(&saved.path);
        let page = extract::extract(&saved.url, &at(&raw, fs::read_to_string(&raw))?)?;
        let resolve = |u: &Url| snapshot.resolve(u, plan, root);
        // Keep offline resolution and its diagnostics independent of the click-only
        // fallback. Use the publisher's URL, not a redirect or a synthesized Go pin.
        // Page::rewrite never writes an absolute URL to an image source.
        let output = page.rewrite(&|url| {
            resolve(url).ok().or_else(|| {
                (url.origin() == root.origin() && safe_url(url)).then(|| url.to_string())
            })
        });
        contents.menu(snapshot, plan, root, saved, &page);
        let mut targets = 0;
        let mut fragments = 0;
        let mut sampled = HashSet::new();
        for url in page.hrefs() {
            let Err(error) = resolve(url) else { continue };
            if remaining > 0
                && sampled.len() < 16
                && let Some(emit) = &mut diagnostic
                && sampled.insert(url)
            {
                let reason = match error {
                    Missing::Fragment => "missing fragment",
                    Missing::Target => "unavailable target",
                };
                let mut dest = url.clone();
                dest.set_query(None);
                emit(&format!("{reason}: {} -> {dest}", saved.url));
                remaining -= 1;
            }
            match error {
                Missing::Fragment => fragments += 1,
                Missing::Target => targets += 1,
            }
        }
        let missing = fragments + targets;
        if missing > 0 {
            snapshot.warnings.add(format!(
                "{}: {missing} unresolved links (missing fragments: {fragments}, unavailable targets: {targets})",
                saved.url
            ));
        }
        if output.len() > format::MAX_HTML as usize {
            return Err(invalid("Rewritten page exceeds the reader limit"));
        }
        let dest = pages.join(&saved.path);
        at(&dest, fs::write(&dest, output))?;
        let start = symbols.len();
        for (name, kind, id) in page.symbols {
            if !id.is_empty() && !saved.anchors.contains(&id) {
                continue;
            }
            let target = target(&saved.path, &id);
            if target.len() > 8192
                || name.len() > 500
                || name.trim().is_empty()
                || name.chars().any(char::is_control)
            {
                snapshot
                    .warnings
                    .add(format!("Invalid symbol on {}", saved.url));
                continue;
            }
            symbol_bytes += name.len() + kind.len() + target.len() + 64;
            if symbols.len() >= 250_000 || symbol_bytes > 60 << 20 {
                return Err(invalid("Website symbol index exceeds pack limit"));
            }
            symbols.push(Symbol { name, kind, target });
        }
        contents.outline(&saved.path, &symbols, start, &page.headings);
    }
    let nodes = contents.finish(&symbols);
    if !nodes.is_empty() {
        let bytes = serde_json::to_vec(&nodes).map_err(|err| invalid(err.to_string()))?;
        if bytes.len() <= 16 << 20 {
            let file = stage.join("navigation.json");
            at(&file, fs::write(&file, bytes))?;
        } else {
            snapshot
                .warnings
                .add("Navigation exceeds the pack limit".into());
        }
    }
    Ok(symbols)
}
