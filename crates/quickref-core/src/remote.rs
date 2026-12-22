//! Browse and install documentation from [DevDocs](https://devdocs.io).
use crate::store::{Library, Source};
use crate::{Result, at, format, http, invalid};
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

const DEVDOCS_CATALOG: &str = "https://devdocs.io/docs.json";
const DEVDOCS_DOCUMENTS: &str = "https://documents.devdocs.io";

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
    /// The exact DevDocs slug to request.
    pub id: String,
    /// The label to show in the version list.
    pub label: String,
}

/// Progress for an individual install. Byte counts are per HTTP response, not
/// estimates for the whole install.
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

fn cached_catalog(root: &Path, refresh: bool) -> Result<Vec<u8>> {
    let directory = root.join("cache");
    let path = directory.join("devdocs-catalog.json");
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
    let bytes = http::get(DEVDOCS_CATALOG, http::MAX_METADATA)?;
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

fn require_devdocs(provider: &str) -> Result<()> {
    if provider != DEVDOCS {
        return Err(invalid(format!("Unknown documentation source: {provider}")));
    }
    Ok(())
}

impl Library {
    /// List the documentation sets offered by DevDocs.
    pub fn catalog(&self, provider: &str, refresh: bool) -> Result<Vec<Docset>> {
        require_devdocs(provider)?;
        self.devdocs_catalog(refresh)
    }

    /// List the installable versions of one documentation set.
    pub fn versions(&self, provider: &str, id: &str) -> Result<Vec<DocsetVersion>> {
        require_devdocs(provider)?;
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

    /// Install an exact DevDocs slug. Versions are encoded in the slug; pass `None` for `version`.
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
        require_devdocs(provider)?;
        if version.is_some() {
            return Err(invalid("DevDocs versions are part of the catalog ID"));
        }
        progress(InstallProgress::Preparing);
        self.install_devdocs(id, &mut progress)
    }

    fn devdocs_entries(&self, refresh: bool) -> Result<Vec<DevDocsEntry>> {
        let bytes = cached_catalog(&self.root, refresh)?;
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
        let pages = download("db.json", DownloadPart::Pages, http::MAX_PAGES)?;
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
