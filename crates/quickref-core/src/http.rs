//! A small blocking HTTP client for documentation sources.
//!
//! Every request is bounded: responses are read with a hard size limit and a
//! read timeout, so a hostile or broken mirror cannot stall the application.
use crate::{Error, Result};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const USER_AGENT: &str = concat!(
    "QuickRef/",
    env!("CARGO_PKG_VERSION"),
    " (offline documentation browser)"
);

/// Cap on a metadata response such as a catalog or a feed.
pub const MAX_METADATA: u64 = 64 * 1024 * 1024;
/// Cap on a downloaded documentation archive.
pub const MAX_ARCHIVE: u64 = 2 * 1024 * 1024 * 1024;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(300))
        .timeout_write(Duration::from_secs(120))
        .user_agent(USER_AGENT)
        .build()
}

fn map(error: ureq::Error, url: &str) -> Error {
    Error::Network(format!("{url}: {error}"))
}

/// Fetch a small document, refusing anything larger than `limit`.
pub fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = agent().get(url).call().map_err(|e| map(e, url))?;
    let mut reader = response.into_reader().take(limit + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Network(format!("{url}: {e}")))?;
    if bytes.len() as u64 > limit {
        return Err(Error::Network(format!("{url}: response is too large")));
    }
    Ok(bytes)
}

/// Fetch a small document as UTF-8 text.
pub fn get_text(url: &str, limit: u64) -> Result<String> {
    let bytes = get(url, limit)?;
    String::from_utf8(bytes).map_err(|_| Error::Network(format!("{url}: response is not UTF-8")))
}

/// Download a document to `destination`, returning the number of bytes written.
pub fn download(url: &str, destination: &Path, limit: u64) -> Result<u64> {
    let response = agent().get(url).call().map_err(|e| map(e, url))?;
    let mut reader = response.into_reader().take(limit + 1);
    let mut file =
        File::create(destination).map_err(|e| Error::File(destination.to_path_buf(), e))?;
    let written = std::io::copy(&mut reader, &mut file)
        .map_err(|e| Error::File(destination.to_path_buf(), e))?;
    file.flush()
        .map_err(|e| Error::File(destination.to_path_buf(), e))?;
    if written as u64 > limit {
        return Err(Error::Network(format!("{url}: download is too large")));
    }
    Ok(written)
}
