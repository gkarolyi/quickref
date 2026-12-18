//! Extract documentation archives with the same safety rules as imported packs.
//!
//! Archives come from the network, so every entry is validated before it is
//! written: paths stay inside the destination, links are refused, and the
//! total size and file count are bounded.
use crate::{Result, at, format, invalid};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 100_000;
const MAX_CONTENT: u64 = 2 * 1024 * 1024 * 1024;

fn write_file(
    destination: &Path,
    relative: &str,
    bytes: impl Read,
    size: u64,
    remaining: &mut u64,
) -> Result<()> {
    if size > *remaining {
        return Err(invalid("Archive contents exceed 2 GiB"));
    }
    if !format::safe_path(relative) {
        return Err(invalid(format!("Unsafe path in archive: {relative:?}")));
    }
    let target = destination.join(relative);
    if let Some(parent) = target.parent() {
        at(parent, fs::create_dir_all(parent))?;
    }
    let mut out = at(
        &target,
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target),
    )?;
    let written = std::io::copy(&mut bytes.take(size + 1), &mut out)
        .map_err(|e| crate::Error::File(target, e))?;
    if written != size {
        return Err(invalid("Archive entry does not match its advertised size"));
    }
    *remaining -= written;
    Ok(())
}

fn tar(archive: &Path, destination: &Path) -> Result<usize> {
    let file = at(archive, File::open(archive))?;
    let mut decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(&mut decoder);
    let mut count = 0usize;
    let mut remaining = MAX_CONTENT;
    for (index, entry) in tar
        .entries()
        .map_err(|e| invalid(format!("Could not read archive: {e}")))?
        .enumerate()
    {
        if index >= MAX_ENTRIES {
            return Err(invalid("Archive contains too many entries"));
        }
        let entry = entry.map_err(|e| invalid(format!("Could not read archive: {e}")))?;
        let kind = entry.header().entry_type();
        let path = entry.path_bytes();
        let path = std::str::from_utf8(&path).map_err(|_| invalid("Archive path is not UTF-8"))?;
        let path = path.trim_start_matches("./");
        if kind.is_dir() && (path.is_empty() || path == ".") {
            continue;
        }
        let path = path.trim_end_matches('/');
        if !format::safe_path(path) {
            return Err(invalid(format!("Unsafe path in archive: {path:?}")));
        }
        // Regular files create their own parents; don't materialize directory or link entries.
        if kind.is_file() {
            let path = path.to_owned();
            let size = entry.size();
            write_file(destination, &path, entry, size, &mut remaining)?;
            count += 1;
        }
    }
    Ok(count)
}

fn zip(archive: &Path, destination: &Path) -> Result<usize> {
    let file = at(archive, File::open(archive))?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| invalid(format!("Could not read archive: {e}")))?;
    if zip.len() > MAX_ENTRIES {
        return Err(invalid("Archive contains too many entries"));
    }
    let mut count = 0;
    let mut remaining = MAX_CONTENT;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|e| invalid(format!("Could not read archive: {e}")))?;
        if entry.enclosed_name().is_none() {
            return Err(invalid("Archive contains an unsafe path"));
        }
        if !entry.is_file() {
            continue;
        }
        let relative = entry.name().trim_start_matches("./").to_owned();
        let size = entry.size();
        write_file(destination, &relative, entry, size, &mut remaining)?;
        count += 1;
    }
    Ok(count)
}

pub fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["tgz", "gz", "zip"]
                .iter()
                .any(|kind| ext.eq_ignore_ascii_case(kind))
        })
}

/// Extract a `.tgz`, `.tar.gz` or `.zip` archive into `destination`.
///
/// Returns the number of files that were written.
pub fn extract(archive: &Path, destination: &Path) -> Result<usize> {
    at(destination, fs::create_dir(destination))?;
    let name = archive
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if name.ends_with(".zip") {
        zip(archive, destination)
    } else if name.ends_with(".tgz") || name.ends_with(".tar.gz") || name.ends_with(".gz") {
        tar(archive, destination)
    } else {
        Err(invalid(format!("Unsupported archive format: {name}")))
    }
}

/// Find the `.docset` directory inside an extracted archive.
pub fn find_docset(root: &Path) -> Result<PathBuf> {
    let mut docsets = Vec::new();
    for entry in at(root, fs::read_dir(root))? {
        let entry = at(root, entry)?;
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("docset"))
            && at(&path, entry.file_type())?.is_dir()
        {
            docsets.push(path);
        }
    }
    match docsets.len() {
        1 => Ok(docsets.remove(0)),
        0 => Err(invalid("The archive does not contain a top-level .docset")),
        _ => Err(invalid("The archive contains more than one .docset")),
    }
}
