//! Browse and install documentation from free, open sources.
//!
//! Two providers are supported:
//!
//! * `devdocs` reads the public catalog of [devdocs.io](https://devdocs.io) and
//!   downloads the raw documentation pages and search index it publishes.
//! * `dash` reads the docset feeds that [Dash](https://kapeli.com/dash) and
//!   [Zeal](https://zealdocs.org) use, and downloads the same `.docset`
//!   archives that Dash installs.
use crate::store::{Library, Source};
use crate::{Error, Result, archive, at, format, http, invalid};
use scraper::Html;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

/// The devdocs.io provider.
pub const DEVDOCS: &str = "devdocs";
/// The Dash and Zeal docset feed provider.
pub const DASH: &str = "dash";

const DEVDOCS_CATALOG: &str = "https://devdocs.io/docs.json";
const DEVDOCS_DOCUMENTS: &str = "https://documents.devdocs.io";
const DASH_MANIFEST: &str = "https://raw.githubusercontent.com/zealdocs/backend/main/docsets.json";
const DASH_CATALOG: &str = "https://api.zealdocs.org/v1/docsets";
const DASH_FEEDS: &str = "https://kapeli.com/feeds";

/// How long a downloaded catalog stays fresh.
const CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// A documentation set that can be downloaded and installed.
#[derive(Clone, Debug, Serialize)]
pub struct Docset {
    /// Provider specific identifier, used to request the download.
    pub id: String,
    /// Display name, for example `Ruby`.
    pub name: String,
    /// The provider that offers this documentation set.
    pub provider: String,
    /// The version this entry offers.
    pub version: String,
    /// Download size in bytes, when the source reports it.
    pub size: u64,
    /// A base64 encoded PNG icon, when the source publishes one.
    pub icon: Option<String>,
    /// The home page of the documented project.
    pub home: Option<String>,
    /// A short attribution notice for the documentation.
    pub attribution: Option<String>,
}

/// One installable version of a documentation set.
#[derive(Clone, Debug, Serialize)]
pub struct DocsetVersion {
    /// The identifier to request, a slug for devdocs and a version for Dash.
    pub id: String,
    /// The label to show in the version list.
    pub label: String,
}

/// Progress for an individual install. Byte counts are per HTTP response, not
/// estimates for the whole install; a fallback download starts at zero again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum InstallProgress {
    Preparing,
    Downloading {
        part: DownloadPart,
        received: u64,
        total: Option<u64>,
    },
    Extracting,
    Installing,
    Indexing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadPart {
    Archive,
    Pages,
    SymbolIndex,
}

#[derive(Deserialize)]
struct DevDocsEntry {
    name: String,
    slug: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    release: String,
    #[serde(default)]
    mtime: Option<u64>,
    #[serde(default)]
    db_size: u64,
    #[serde(default)]
    attribution: Option<String>,
    #[serde(default)]
    links: HashMap<String, String>,
}

#[derive(Deserialize)]
struct DashManifestEntry {
    title: Option<String>,
    source: Option<String>,
    #[serde(rename = "versionPrefix")]
    version_prefix: Option<String>,
}

#[derive(Deserialize)]
struct DashCatalogEntry {
    name: String,
    title: String,
    #[serde(default)]
    versions: Vec<Option<String>>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Deserialize)]
pub struct DevDocsIndex {
    #[serde(default)]
    pub entries: Vec<DevDocsIndexEntry>,
}

#[derive(Deserialize)]
pub struct DevDocsIndexEntry {
    pub name: String,
    pub path: String,
    #[serde(default, rename = "type")]
    pub kind: String,
}

/// The versions and download locations published by a Dash docset feed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DashFeed {
    pub latest: String,
    pub versions: Vec<String>,
    pub urls: Vec<String>,
}

fn text(element: ego_tree::NodeRef<'_, scraper::Node>) -> String {
    element
        .descendants()
        .filter_map(|node| node.value().as_text())
        .map(|text| text.text.to_string())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Parse a Dash docset feed.
///
/// The feed is XML, but it only uses elements and text, so the HTML parser
/// reads it faithfully enough for the handful of values QuickRef needs.
pub fn parse_feed(xml: &str) -> DashFeed {
    let document = Html::parse_document(xml);
    let mut feed = DashFeed::default();
    let mut entry = None;
    for node in document.tree.root().descendants() {
        if let Some(element) = node.value().as_element()
            && element.name() == "entry"
            && entry.is_none()
        {
            entry = Some(node);
        }
    }
    let Some(entry) = entry else {
        return feed;
    };
    for child in entry.children() {
        let Some(element) = child.value().as_element() else {
            continue;
        };
        match element.name() {
            "version" if feed.latest.is_empty() => feed.latest = text(child),
            "url" => {
                let value = text(child);
                if !value.is_empty() {
                    feed.urls.push(value);
                }
            }
            "other-versions" => {
                for version in child.descendants() {
                    let Some(element) = version.value().as_element() else {
                        continue;
                    };
                    if element.name() != "version" {
                        continue;
                    }
                    let mut name = String::new();
                    for named in version.children() {
                        if let Some(element) = named.value().as_element()
                            && element.name() == "name"
                        {
                            name = text(named);
                        }
                    }
                    if !name.is_empty() {
                        feed.versions.push(name);
                    }
                }
            }
            _ => {}
        }
    }
    if !feed.latest.is_empty() {
        feed.versions.retain(|version| version != &feed.latest);
        feed.versions.insert(0, feed.latest.clone());
    }
    feed
}

/// Turn a devdocs.io slug into a stable source identifier.
pub fn devdocs_source_id(slug: &str) -> String {
    let mut id = String::with_capacity(slug.len());
    for character in slug.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
            id.push(character.to_ascii_lowercase());
        } else {
            id.push('-');
        }
    }
    let id = id.trim_matches('-').to_string();
    if id.is_empty() {
        "docset".to_string()
    } else {
        id
    }
}

/// Keep an attribution notice readable and single line.
///
/// The sources publish attribution as HTML fragments with line breaks, which
/// a source label cannot hold.
fn attribution(value: &str) -> String {
    let html = Html::parse_fragment(value);
    let root = html.root_element();
    let text = root
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    text.chars()
        .take(2000)
        .collect::<String>()
        .trim()
        .to_string()
}

/// The page file name for a devdocs.io page path.
pub fn devdocs_page(path: &str) -> Option<String> {
    let page = format!("{path}.html");
    format::safe_path(&page).then_some(page)
}

fn cached(
    root: &Path,
    key: &str,
    refresh: bool,
    load: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    let directory = root.join("cache");
    let path = directory.join(format!("{key}.json"));
    if !refresh
        && let Ok(meta) = fs::metadata(&path)
        && let Ok(modified) = meta.modified()
        && SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age < CACHE_TTL)
        && let Ok(bytes) = fs::read(&path)
    {
        return Ok(bytes);
    }
    let bytes = load()?;
    at(&directory, fs::create_dir_all(&directory))?;
    // Another client may be reading the catalog during a refresh. Publish only
    // complete responses; a failed cache write still leaves the old one intact.
    if let Ok(mut file) = tempfile::NamedTempFile::new_in(&directory)
        && std::io::Write::write_all(&mut file, &bytes).is_ok()
    {
        let _ = file.persist(&path);
    }
    Ok(bytes)
}

impl Library {
    /// List the documentation sets offered by a provider.
    pub fn catalog(&self, provider: &str, refresh: bool) -> Result<Vec<Docset>> {
        match provider {
            DEVDOCS => self.devdocs_catalog(refresh),
            DASH => self.dash_catalog(refresh),
            other => Err(invalid(format!("Unknown documentation source: {other}"))),
        }
    }

    /// List the installable versions of one documentation set.
    pub fn versions(&self, provider: &str, id: &str) -> Result<Vec<DocsetVersion>> {
        match provider {
            DEVDOCS => {
                let entries = self.devdocs_entries(false)?;
                let name = devdocs_name(id, &entries);
                Ok(entries
                    .iter()
                    .filter(|entry| entry.name == name)
                    .map(|entry| DocsetVersion {
                        id: entry.slug.clone(),
                        label: devdocs_label(entry),
                    })
                    .collect())
            }
            DASH => {
                let (_, feed) = self.dash_feed(id)?;
                Ok(feed
                    .versions
                    .iter()
                    .map(|version| DocsetVersion {
                        id: version.clone(),
                        label: version.clone(),
                    })
                    .collect())
            }
            other => Err(invalid(format!("Unknown documentation source: {other}"))),
        }
    }

    /// Download and install a documentation set.
    pub fn install_docset(
        &mut self,
        provider: &str,
        id: &str,
        version: Option<&str>,
    ) -> Result<Source> {
        self.install_docset_with_progress(provider, id, version, |_| {})
    }

    /// Download and install a docset, reporting progress from the calling thread.
    pub fn install_docset_with_progress(
        &mut self,
        provider: &str,
        id: &str,
        version: Option<&str>,
        mut progress: impl FnMut(InstallProgress),
    ) -> Result<Source> {
        progress(InstallProgress::Preparing);
        match provider {
            DEVDOCS => self.install_devdocs(id, &mut progress),
            DASH => self.install_dash(id, version, &mut progress),
            other => Err(invalid(format!("Unknown documentation source: {other}"))),
        }
    }

    fn devdocs_entries(&self, refresh: bool) -> Result<Vec<DevDocsEntry>> {
        let bytes = cached(&self.root, "devdocs-catalog", refresh, || {
            http::get(DEVDOCS_CATALOG, http::MAX_METADATA)
        })?;
        serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("devdocs.io returned an unexpected catalog: {e}")))
    }

    fn devdocs_catalog(&self, refresh: bool) -> Result<Vec<Docset>> {
        let entries = self.devdocs_entries(refresh)?;
        Ok(entries
            .iter()
            .map(|entry| Docset {
                id: entry.slug.clone(),
                name: entry.name.clone(),
                provider: DEVDOCS.to_string(),
                version: devdocs_label(entry),
                size: entry.db_size,
                icon: None,
                home: entry.links.get("home").cloned(),
                attribution: entry.attribution.as_deref().map(attribution),
            })
            .collect())
    }

    fn dash_manifest(&self, refresh: bool) -> Result<HashMap<String, DashManifestEntry>> {
        let bytes = cached(&self.root, "dash-manifest", refresh, || {
            http::get(DASH_MANIFEST, http::MAX_METADATA)
        })?;
        serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("The Dash manifest is unexpected: {e}")))
    }

    fn dash_catalog_entries(&self, refresh: bool) -> Result<HashMap<String, DashCatalogEntry>> {
        let bytes = cached(&self.root, "dash-catalog", refresh, || {
            http::get(DASH_CATALOG, http::MAX_METADATA)
        })?;
        let entries: Vec<DashCatalogEntry> = serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("The Dash catalog is unexpected: {e}")))?;
        Ok(entries
            .into_iter()
            .map(|entry| (entry.name.clone(), entry))
            .collect())
    }

    fn dash_feed(&self, id: &str) -> Result<(String, DashFeed)> {
        let manifest = self.dash_manifest(false)?;
        let entry = manifest
            .get(id)
            .ok_or_else(|| invalid(format!("Unknown Dash docset: {id}")))?;
        let feed_name = entry.source.as_deref().unwrap_or(id);
        let url = format!("{DASH_FEEDS}/{feed_name}.xml");
        let xml = http::get_text(&url, http::MAX_METADATA)?;
        let mut feed = parse_feed(&xml);
        // Zeal splits families such as Ruby into entries that share one Dash feed.
        // Keep the feed's actual latest version for the unversioned download URL.
        if let Some(prefix) = &entry.version_prefix {
            feed.versions.retain(|version| version.starts_with(prefix));
        }
        if feed.versions.is_empty() {
            return Err(invalid(format!(
                "The Dash feed does not list an installable version for {id}."
            )));
        }
        Ok((feed_name.to_string(), feed))
    }

    fn dash_catalog(&self, refresh: bool) -> Result<Vec<Docset>> {
        let manifest = self.dash_manifest(refresh)?;
        let catalog = self.dash_catalog_entries(refresh)?;
        let mut docsets = Vec::with_capacity(manifest.len());
        for (id, entry) in manifest {
            let published = catalog.get(&id);
            docsets.push(Docset {
                id: id.clone(),
                name: entry
                    .title
                    .clone()
                    .or_else(|| published.as_ref().map(|entry| entry.title.clone()))
                    .unwrap_or_else(|| id.clone()),
                provider: DASH.to_string(),
                version: published
                    .and_then(|entry| entry.versions.iter().flatten().next().cloned())
                    .unwrap_or_default(),
                size: published.and_then(|entry| entry.size).unwrap_or(0),
                icon: published.and_then(|entry| entry.icon.clone()),
                home: None,
                attribution: Some(format!(
                    "Dash docset feed: {id}. See the documentation for its license."
                )),
            });
        }
        docsets.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
        Ok(docsets)
    }

    fn install_dash(
        &mut self,
        id: &str,
        version: Option<&str>,
        progress: &mut impl FnMut(InstallProgress),
    ) -> Result<Source> {
        let (feed_name, feed) = self.dash_feed(id)?;
        let requested = version
            .filter(|value| !value.is_empty())
            .unwrap_or(&feed.versions[0]);
        if !feed.versions.iter().any(|version| version == requested) {
            return Err(invalid(format!(
                "The Dash feed does not list {id} {requested}."
            )));
        }
        let temporary = at(Path::new("."), tempfile::tempdir())?;
        let archive_path = temporary.path().join("download.tgz");
        let mut candidates = Vec::new();
        if requested == feed.latest {
            // The unversioned feed always serves the newest build.
            candidates.push(format!("{DASH_FEEDS}/{feed_name}.tgz"));
        }
        candidates.push(format!(
            "{DASH_FEEDS}/zzz/versions/{feed_name}/{}/{feed_name}.tgz",
            percent_encoding::utf8_percent_encode(requested, percent_encoding::NON_ALPHANUMERIC)
        ));
        let mut errors = Vec::new();
        let mut downloaded = false;
        for url in &candidates {
            let report = |received, total| InstallProgress::Downloading {
                part: DownloadPart::Archive,
                received,
                total,
            };
            progress(report(0, None));
            match http::download_archive(url, &archive_path, |received, total| {
                progress(report(received, total))
            }) {
                Ok(()) => {
                    downloaded = true;
                    break;
                }
                Err(error) => errors.push(error.to_string()),
            }
        }
        if !downloaded {
            return Err(Error::Network(format!(
                "Could not download {id}: {}",
                errors.join("; ")
            )));
        }
        progress(InstallProgress::Extracting);
        let extracted = temporary.path().join("extracted");
        archive::extract(&archive_path, &extracted)?;
        let docset = archive::find_docset(&extracted)?;
        progress(InstallProgress::Installing);
        // A downloaded bundle's plist may omit the version; the feed selected this release.
        self.import_directory(&docset, Some(requested), || {
            progress(InstallProgress::Indexing)
        })
    }

    fn install_devdocs(
        &mut self,
        slug: &str,
        progress: &mut impl FnMut(InstallProgress),
    ) -> Result<Source> {
        self.install_devdocs_with(slug, progress, |url, limit, report| {
            http::get_with_progress(url, limit, report)
        })
    }

    fn install_devdocs_with(
        &mut self,
        slug: &str,
        progress: &mut impl FnMut(InstallProgress),
        mut fetch: impl FnMut(&str, u64, &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>>,
    ) -> Result<Source> {
        let entries = self.devdocs_entries(false)?;
        let entry = entries
            .iter()
            .find(|entry| entry.slug == slug)
            .ok_or_else(|| invalid(format!("devdocs.io does not publish {slug}.")))?;
        // Use the catalog revision as the cache key, as the DevDocs client does.
        let revision = entry
            .mtime
            .map(|mtime| format!("?{mtime}"))
            .unwrap_or_default();
        let mut download = |file: &str, part, limit| {
            let url = format!("{DEVDOCS_DOCUMENTS}/{slug}/{file}{revision}");
            let report = |received, total| InstallProgress::Downloading {
                part,
                received,
                total,
            };
            progress(report(0, None));
            fetch(&url, limit, &mut |received, total| {
                progress(report(received, total))
            })
        };
        let pages = download("db.json", DownloadPart::Pages, http::MAX_ARCHIVE)?;
        let index = download("index.json", DownloadPart::SymbolIndex, http::MAX_METADATA)?;
        progress(InstallProgress::Extracting);
        let pages: HashMap<String, String> = serde_json::from_slice(&pages).map_err(|e| {
            invalid(format!(
                "devdocs.io returned unexpected pages for {slug}: {e}"
            ))
        })?;
        let index: DevDocsIndex = serde_json::from_slice(&index).map_err(|e| {
            invalid(format!(
                "devdocs.io returned an unexpected index for {slug}: {e}"
            ))
        })?;
        let temporary = at(Path::new("."), tempfile::tempdir())?;
        let pack = temporary.path().join("pack");
        let pages_directory = pack.join("pages");
        at(&pages_directory, fs::create_dir_all(&pages_directory))?;
        for (path, html) in &pages {
            let Some(page) = devdocs_page(path) else {
                continue;
            };
            let file = pages_directory.join(&page);
            if let Some(parent) = file.parent() {
                at(parent, fs::create_dir_all(parent))?;
            }
            at(&file, fs::write(&file, html))?;
        }
        let symbols = devdocs_symbols(&index);
        let manifest = format::Manifest {
            format_version: 1,
            id: devdocs_source_id(slug),
            name: entry.name.clone(),
            version: devdocs_label(entry),
            attribution: entry
                .attribution
                .as_deref()
                .map(attribution)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    format!(
                        "Documentation from devdocs.io: {}. See the documentation for its license.",
                        entry.name
                    )
                }),
        };
        let manifest_path = pack.join("manifest.json");
        at(
            &manifest_path,
            fs::write(
                &manifest_path,
                serde_json::to_vec_pretty(&manifest).map_err(|e| invalid(e.to_string()))?,
            ),
        )?;
        let symbols_path = pack.join("symbols.json");
        at(
            &symbols_path,
            fs::write(
                &symbols_path,
                serde_json::to_vec_pretty(&symbols).map_err(|e| invalid(e.to_string()))?,
            ),
        )?;
        progress(InstallProgress::Installing);
        self.import_directory(&pack, None, || progress(InstallProgress::Indexing))
    }
}

#[test]
fn devdocs_install_is_searchable_from_another_client_without_reopening() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let reader = Library::open(root).unwrap();
    let mut installer = Library::open(root).unwrap();
    fs::create_dir_all(root.join("cache")).unwrap();
    fs::write(
        root.join("cache/devdocs-catalog.json"),
        r#"[{"name":"Python","slug":"python~3.13","release":"3.13","mtime":42}]"#,
    )
    .unwrap();
    let mut stages = Vec::new();
    let source = installer.install_devdocs_with("python~3.13", &mut |stage| stages.push(stage), |url, limit, report| {
        let bytes = match url.strip_prefix(DEVDOCS_DOCUMENTS).unwrap() {
            "/python~3.13/db.json?42" => r#"{"index":"<h1 id='dict.get'>dict.get</h1>"}"#,
            "/python~3.13/index.json?42" => r#"{"entries":[{"name":"dict.get","path":"index#dict.get","type":"Method"}]}"#,
            _ => panic!("unexpected document URL: {url}"),
        };
        let size = bytes.len() as u64;
        assert!(size <= limit);
        report(size, Some(size));
        Ok(bytes.as_bytes().to_vec())
    }).unwrap();
    assert_eq!(source.version, "3.13");
    assert_eq!(stages.last(), Some(&InstallProgress::Indexing));
    let hits = reader
        .search_picker_in("dict.get", Some((&source.id, Some("3.13"))))
        .unwrap();
    assert_eq!(hits.len(), 1);
    let doc = reader.document(&hits[0].hit.id, None).unwrap();
    assert_eq!(doc.fragment.as_deref(), Some("dict.get"));
    assert!(doc.html.contains("dict.get"));
}

fn devdocs_label(entry: &DevDocsEntry) -> String {
    if !entry.release.is_empty() {
        entry.release.clone()
    } else if !entry.version.is_empty() {
        entry.version.clone()
    } else {
        entry.slug.clone()
    }
}

/// The display name of a devdocs.io entry, looked up by slug.
fn devdocs_name(slug: &str, entries: &[DevDocsEntry]) -> String {
    entries
        .iter()
        .find(|entry| entry.slug == slug)
        .map(|entry| entry.name.clone())
        .unwrap_or_default()
}

/// Build pack symbols from a devdocs.io search index.
pub fn devdocs_symbols(index: &DevDocsIndex) -> Vec<format::Symbol> {
    let mut symbols = Vec::with_capacity(index.entries.len());
    for entry in &index.entries {
        let (path, fragment) = match entry.path.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment)),
            None => (entry.path.as_str(), None),
        };
        let Some(page) = devdocs_page(path) else {
            continue;
        };
        let kind = if entry.kind.is_empty() {
            "symbol".to_string()
        } else {
            entry.kind.clone()
        };
        symbols.push(format::Symbol {
            name: entry.name.clone(),
            kind,
            target: match fragment {
                Some(fragment) if !fragment.is_empty() => format!("{page}#{fragment}"),
                _ => page,
            },
        });
    }
    symbols
}
