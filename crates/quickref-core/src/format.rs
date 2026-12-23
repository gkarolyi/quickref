use crate::{Result, at, invalid, navigation};
use cap_std::{ambient_authority, fs::Dir};
use rusqlite::{Connection, OpenFlags, PrepFlags, config::DbConfig, limits::Limit};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};

const MAX_METADATA: u64 = 64 * 1024 * 1024;
const MAX_CONTENT: u64 = 2 * 1024 * 1024 * 1024;
const MAX_FILES: usize = 100_000;
const MAX_SYMBOLS: usize = 250_000;
pub(crate) const MAX_HTML: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub attribution: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub target: String,
}
pub(crate) struct IndexedSymbol {
    pub name: String,
    pub kind: String,
    pub page: String,
    pub fragment: Option<String>,
}

pub(crate) struct Pack {
    pub manifest: Manifest,
    pub symbols: Vec<IndexedSymbol>,
    pub navigation: Option<Vec<u8>>,
}

fn open(path: &Path) -> Result<Dir> {
    at(path, Dir::open_ambient_dir(path, ambient_authority()))
}

pub(crate) fn label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

pub(crate) fn validate_manifest(manifest: &Manifest) -> Result<()> {
    if manifest.format_version != 1 {
        return Err(invalid(format!(
            "Unsupported QuickRef pack format version {} (expected 1)",
            manifest.format_version
        )));
    }
    if manifest.id.len() > 80
        || manifest.id.is_empty()
        || !manifest.id.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_' | b'.')
        })
        || !manifest.id.as_bytes()[0].is_ascii_alphanumeric()
    {
        return Err(invalid(
            "Source id must start with a letter or digit and contain only lowercase ASCII letters, digits, '.', '_' or '-'",
        ));
    }
    if !label(&manifest.name, 200)
        || !label(&manifest.version, 100)
        || !label(&manifest.attribution, 2000)
    {
        return Err(invalid(
            "Invalid or missing source name, version, or attribution",
        ));
    }
    Ok(())
}

fn component(value: &str) -> bool {
    let stem = value.split('.').next().unwrap_or("").to_ascii_uppercase();
    !value.is_empty()
        && value.len() <= 255
        && !value.ends_with(['.', ' '])
        && !value
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| suffix.chars().count() == 1 && "0123456789¹²³".contains(suffix))
}

pub(crate) fn safe_path(path: &str) -> bool {
    path.len() <= 4096 && path.split('/').count() <= 64 && path.split('/').all(component)
}

pub(crate) fn decode(value: &str) -> Option<String> {
    for (i, byte) in value.bytes().enumerate() {
        if byte == b'%'
            && !value
                .as_bytes()
                .get(i + 1..i + 3)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        {
            return None;
        }
    }
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .ok()
        .map(|s| s.into_owned())
}

// Check each intermediate component, not just the final file. The capability
// also prevents a concurrent symlink swap from following a path outside root.
pub(crate) fn regular(dir: &Dir, path: &str) -> Result<u64> {
    if !safe_path(path) {
        return Err(invalid(format!("Unsafe path: {path:?}")));
    }
    for (offset, _) in path.match_indices('/') {
        let parent = &path[..offset];
        if !at(parent, dir.symlink_metadata(parent))?.is_dir() {
            return Err(invalid(format!("Not a real directory: {parent:?}")));
        }
    }
    let meta = at(path, dir.symlink_metadata(path))?;
    if !meta.is_file() {
        return Err(invalid(format!(
            "Not a regular file (links are not accepted): {path:?}"
        )));
    }
    Ok(meta.len())
}

pub(crate) fn read(dir: &Dir, path: &str, limit: u64) -> Result<Vec<u8>> {
    if regular(dir, path)? > limit {
        return Err(invalid(format!("File is too large: {path:?}")));
    }
    let mut bytes = Vec::new();
    at(
        path,
        at(path, dir.open(path))?
            .take(limit + 1)
            .read_to_end(&mut bytes),
    )?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!("File is too large: {path:?}")));
    }
    Ok(bytes)
}

fn json<T: serde::de::DeserializeOwned>(dir: &Dir, path: &str, limit: u64) -> Result<T> {
    serde_json::from_slice(&read(dir, path, limit)?).map_err(|e| invalid(format!("{path}: {e}")))
}

fn documents(root: &Dir, path: &str) -> Result<Dir> {
    for (offset, _) in path.match_indices('/').chain([(path.len(), "")]) {
        let parent = &path[..offset];
        if !at(parent, root.symlink_metadata(parent))?.is_dir() {
            return Err(invalid(format!("Not a real directory: {parent:?}")));
        }
    }
    at(path, root.open_dir(path))
}

pub(crate) fn html_page(path: &str) -> bool {
    matches!(
        path.rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .as_deref(),
        Some("html" | "htm" | "xhtml")
    )
}

fn index(symbols: Vec<Symbol>, pages: &Dir) -> Result<Vec<IndexedSymbol>> {
    if symbols.is_empty() || symbols.len() > MAX_SYMBOLS {
        return Err(invalid(format!(
            "Index must contain 1–{MAX_SYMBOLS} symbols"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    symbols
        .into_iter()
        .enumerate()
        .map(|(i, symbol)| {
            let fail =
                |reason: &str| invalid(format!("Symbol {} ({:?}): {reason}", i + 1, symbol.name));
            if !label(&symbol.name, 500) || !label(&symbol.kind, 100) || symbol.target.len() > 8192
            {
                return Err(fail("invalid name, kind or target"));
            }
            let (raw, fragment) = symbol
                .target
                .split_once('#')
                .map_or((symbol.target.as_str(), None), |(p, f)| (p, Some(f)));
            let page = decode(raw)
                .filter(|s| safe_path(s) && !raw.contains('?'))
                .ok_or_else(|| fail("unsafe relative page path"))?;
            if !html_page(&page) {
                return Err(fail("target is not an HTML page"));
            }
            let fragment = fragment
                .filter(|s| !s.is_empty())
                .map(|s| {
                    decode(s)
                        .filter(|s| !s.chars().any(char::is_control))
                        .ok_or_else(|| fail("invalid fragment"))
                })
                .transpose()?;
            if seen.insert(page.clone()) {
                let len = regular(pages, &page).map_err(|e| fail(&e.to_string()))?;
                if len > MAX_HTML {
                    return Err(fail("HTML page is too large"));
                }
            }
            Ok(IndexedSymbol {
                name: symbol.name,
                kind: symbol.kind,
                page,
                fragment,
            })
        })
        .collect()
}

/// Read a target from a Dash search index.
///
/// Dash writes the entry name in front of the location, for example
/// `<dash_entry_name=Read>docs/http.html#//dash_ref_Read/Method/Read/0`, and
/// addresses anchors with its own `//dash_ref_` scheme. The location is kept
/// and the anchor is reduced to the identifier that the page really uses.
fn dash_target(raw: &str, anchor: Option<&str>) -> String {
    let mut rest = raw;
    while let Some(stripped) = rest.strip_prefix('<') {
        match stripped.find('>') {
            Some(index) => rest = &stripped[index + 1..],
            None => break,
        }
    }
    let (page, fragment) = match rest.split_once('#') {
        Some((page, fragment)) => (page, Some(fragment)),
        None => (rest, None),
    };
    let Some(fragment) = anchor.filter(|s| !s.is_empty()).or(fragment) else {
        return page.to_string();
    };
    let Some(anchor) = fragment.strip_prefix("//dash_ref_") else {
        return format!("{page}#{fragment}");
    };
    let name = anchor.split('/').next().unwrap_or_default();
    if name.is_empty() {
        page.to_string()
    } else {
        format!("{page}#{name}")
    }
}

fn dash(root: &Dir) -> Result<(Manifest, Vec<Symbol>)> {
    let plist: plist::Dictionary =
        plist::from_bytes(&read(root, "Contents/Info.plist", 1024 * 1024)?)
            .map_err(|e| invalid(format!("Contents/Info.plist: {e}")))?;
    let get = |key| {
        plist
            .get(key)
            .and_then(plist::Value::as_string)
            .filter(|s| !s.trim().is_empty())
    };
    let name = get("CFBundleName").ok_or_else(|| invalid("Info.plist requires CFBundleName"))?;
    let id = get("DocSetPlatformFamily")
        .or_else(|| get("CFBundleIdentifier"))
        .unwrap_or(name);
    let id = id
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let manifest = Manifest {
        format_version: 1,
        id,
        name: name.into(),
        version: get("CFBundleShortVersionString")
            .or_else(|| get("CFBundleVersion"))
            .unwrap_or("unknown")
            .into(),
        attribution: format!(
            "Imported Dash docset: {name}. See the documentation for its license."
        ),
    };
    // Read only the selected main database, not adjacent journals. SQLite sees
    // a private snapshot rather than opening a path in the untrusted docset.
    let path = "Contents/Resources/docSet.dsidx";
    let temp = at(path, tempfile::tempdir())?;
    let snapshot = temp.path().join("snapshot.sqlite");
    at(path, fs::write(&snapshot, read(root, path, MAX_METADATA)?))?;
    let db = Connection::open_with_flags(&snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 128 * 1024)?;
    let query = dash_index_query(&db)?;
    let mut stmt = db.prepare_with_flags(query, PrepFlags::SQLITE_PREPARE_NO_VTAB)?;
    let rows = stmt.query_map([MAX_SYMBOLS as i64 + 1], |row| {
        let raw: String = row.get(2)?;
        let anchor: Option<String> = row.get(3)?;
        Ok(Symbol {
            name: row.get(0)?,
            kind: row.get(1)?,
            target: dash_target(&raw, anchor.as_deref()),
        })
    })?;
    Ok((manifest, rows.collect::<rusqlite::Result<_>>()?))
}

fn dash_index_query(db: &Connection) -> Result<&'static str> {
    let table_count =
        |names| -> rusqlite::Result<i64> { db.query_row(names, [], |row| row.get(0)) };
    if table_count(
        "SELECT count(*) FROM pragma_table_list
         WHERE schema = 'main' AND type = 'table' AND lower(name) = 'searchindex'",
    )? == 1
    {
        return Ok("SELECT name, type, path, NULL FROM main.searchIndex LIMIT ?1");
    }
    if table_count(
        "SELECT count(*) FROM pragma_table_list
         WHERE schema = 'main' AND type = 'table'
           AND lower(name) IN ('ztoken', 'ztokenmetainformation', 'zfilepath', 'ztokentype')",
    )? != 4
    {
        return Err(invalid(
            "docSet.dsidx must contain a standard searchIndex table or the four legacy ZDash tables",
        ));
    }
    // Read the legacy Core Data relationships directly, even if another app
    // has added a searchIndex view. LEFT JOINs surface broken references as
    // NULL paths/types so a malformed index is rejected rather than truncated.
    Ok(
        "SELECT token.ztokenname, kind.ztypename, file.zpath, metadata.zanchor
         FROM main.ztoken AS token
         LEFT JOIN main.ztokentype AS kind ON kind.z_pk = token.ztokentype
         LEFT JOIN main.ztokenmetainformation AS metadata ON metadata.z_pk = token.zmetainformation
         LEFT JOIN main.zfilepath AS file ON file.z_pk = metadata.zfile
         LIMIT ?1",
    )
}

pub(crate) fn load(path: &Path) -> Result<(Pack, Dir)> {
    let root = open(path)?;
    let is_dash = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docset"));
    let (manifest, symbols, pages) = if is_dash {
        let (manifest, symbols) = dash(&root)?;
        (
            manifest,
            symbols,
            documents(&root, "Contents/Resources/Documents")?,
        )
    } else {
        (
            json(&root, "manifest.json", 64 * 1024)?,
            json(&root, "symbols.json", MAX_METADATA)?,
            documents(&root, "pages")?,
        )
    };
    validate_manifest(&manifest)?;
    Ok((
        Pack {
            manifest,
            symbols: index(symbols, &pages)?,
            navigation: if is_dash {
                None
            } else {
                navigation::read(&root)?
            },
        },
        pages,
    ))
}

pub(crate) fn copy_pages(dir: &Dir, destination: &Path) -> Result<()> {
    fn visit(
        dir: &Dir,
        dest: &Path,
        prefix: &str,
        count: &mut usize,
        bytes: &mut u64,
    ) -> Result<()> {
        for entry in at(dest, dir.entries())? {
            let entry = at(dest, entry)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("Content filename is not UTF-8"))?;
            let relative = format!("{prefix}{name}");
            *count += 1;
            if *count > MAX_FILES || !safe_path(&relative) {
                return Err(invalid(format!(
                    "Too many files or unsafe content path: {relative:?}"
                )));
            }
            let target = dest.join(&name);
            let kind = at(&relative, entry.file_type())?;
            if kind.is_dir() {
                at(&target, fs::create_dir(&target))?;
                visit(
                    &at(&relative, dir.open_dir(&name))?,
                    &target,
                    &format!("{relative}/"),
                    count,
                    bytes,
                )?;
            } else if kind.is_file() {
                let mut out = at(
                    &target,
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target),
                )?;
                let mut input = at(&relative, dir.open(&name))?.take(*bytes + 1);
                let size = at(&relative, std::io::copy(&mut input, &mut out))?;
                *bytes = bytes
                    .checked_sub(size)
                    .ok_or_else(|| invalid("Content exceeds 2 GiB"))?;
            } else {
                return Err(invalid(format!(
                    "Links and special files are not accepted: {relative:?}"
                )));
            }
        }
        Ok(())
    }
    at(destination, fs::create_dir(destination))?;
    let mut count = 0;
    let mut remaining = MAX_CONTENT;
    visit(dir, destination, "", &mut count, &mut remaining)
}

pub fn validate_pack(path: &Path) -> Result<Manifest> {
    let (pack, pages) = load(path)?;
    let temp = at(path, tempfile::tempdir())?;
    let staged = temp.path().join("pages");
    copy_pages(&pages, &staged)?;
    if let Some(bytes) = pack.navigation {
        navigation::validate(&bytes, &open(&staged)?)?;
    }
    Ok(pack.manifest)
}

pub fn build_pack(source: &Path, output: &Path) -> Result<Manifest> {
    if output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docset"))
    {
        return Err(invalid(
            "QuickRef pack output must not have the .docset suffix",
        ));
    }
    let dir = open(source)?;
    let manifest: Manifest = json(&dir, "manifest.json", 64 * 1024)?;
    validate_manifest(&manifest)?;
    let tsv = String::from_utf8(read(&dir, "symbols.tsv", MAX_METADATA)?)
        .map_err(|_| invalid("symbols.tsv must be UTF-8"))?;
    let symbols: Vec<_> = tsv
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(|(i, line)| {
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                [name, kind, target] => Ok(Symbol {
                    name: (*name).into(),
                    kind: (*kind).into(),
                    target: (*target).into(),
                }),
                _ => Err(invalid(format!(
                    "symbols.tsv line {}: expected name, kind and target separated by tabs",
                    i + 1
                ))),
            }
        })
        .collect::<Result<_>>()?;
    let pages = documents(&dir, "pages")?;
    let encoded = serde_json::to_vec_pretty(&symbols).map_err(|e| invalid(e.to_string()))?;
    if encoded.len() as u64 > MAX_METADATA {
        return Err(invalid("Generated symbols.json is too large"));
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Stage outside the source tree so nested output paths cannot copy themselves.
    let temp = at(output, tempfile::tempdir())?;
    let staged = temp.path().join("pages");
    copy_pages(&pages, &staged)?;
    let snapshot = open(&staged)?;
    index(symbols, &snapshot)?;
    let navigation = navigation::read(&dir)?;
    if let Some(bytes) = &navigation {
        navigation::validate(bytes, &snapshot)?;
    }
    if !parent.is_dir() {
        return Err(invalid("Output parent directory does not exist"));
    }
    at(output, fs::create_dir(output))?;
    let result = (|| {
        copy_pages(&snapshot, &output.join("pages"))?;
        if let Some(bytes) = navigation {
            let file = output.join("navigation.json");
            at(&file, fs::write(&file, bytes))?;
        }
        let file = output.join("manifest.json");
        at(
            &file,
            fs::write(
                &file,
                serde_json::to_vec_pretty(&manifest).map_err(|e| invalid(e.to_string()))?,
            ),
        )?;
        let file = output.join("symbols.json");
        at(&file, fs::write(&file, encoded))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(output);
    }
    result.map(|_| manifest)
}
