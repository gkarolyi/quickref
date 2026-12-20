//! A small blocking HTTP client for documentation sources.
//!
//! Every request is bounded: responses are read with a hard size limit and a
//! read timeout, so a hostile or broken mirror cannot stall the application.
use crate::{Error, Result};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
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
    get_with_progress(url, limit, |_, _| {})
}

pub fn get_with_progress(
    url: &str,
    limit: u64,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>> {
    let response = agent().get(url).call().map_err(|e| map(e, url))?;
    let mut bytes = Vec::new();
    transfer(response, url, limit, progress, |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(bytes)
}

/// Fetch a small document as UTF-8 text.
pub fn get_text(url: &str, limit: u64) -> Result<String> {
    let bytes = get(url, limit)?;
    String::from_utf8(bytes).map_err(|_| Error::Network(format!("{url}: response is not UTF-8")))
}

/// Download a document to `destination` without buffering it in memory.
pub fn download(
    url: &str,
    destination: &Path,
    limit: u64,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let response = agent().get(url).call().map_err(|e| map(e, url))?;
    save(response, url, destination, limit, progress)
}

fn save(
    response: ureq::Response,
    url: &str,
    destination: &Path,
    limit: u64,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    if response.status() != 200 {
        return Err(Error::Network(format!(
            "{url}: expected a complete archive"
        )));
    }
    let mut file = crate::at(destination, File::create(destination))?;
    transfer(response, url, limit, progress, |chunk| {
        crate::at(destination, file.write_all(chunk))
    })?;
    crate::at(destination, file.flush())
}

/// Use up to four connections for large archives when the origin supports
/// byte ranges and provides a strong validator. Any mismatch falls back to
/// one ordinary download instead of mixing bytes from different revisions.
pub fn download_archive(
    url: &str,
    destination: &Path,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    download_with_ranges(url, destination, MAX_ARCHIVE, 32 * 1024 * 1024, progress)
}

fn download_with_ranges(
    url: &str,
    destination: &Path,
    limit: u64,
    threshold: u64,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let client = agent();
    let probe = client
        .get(url)
        .set("Range", "bytes=0-0")
        .set("Accept-Encoding", "identity")
        .call();
    if let Ok(probe) = probe {
        if probe.status() == 200 {
            return save(probe, url, destination, limit, progress);
        }
        let total = probe
            .header("Content-Range")
            .and_then(|value| value.strip_prefix("bytes 0-0/"))
            .and_then(|value| value.parse::<u64>().ok());
        let validator = probe
            .header("ETag")
            .filter(|value| value.len() >= 2 && value.starts_with('"') && value.ends_with('"'));
        if let (206, Some(total), Some(validator)) = (probe.status(), total, validator) {
            if total > limit {
                return Err(Error::Network(format!("{url}: response is too large")));
            }
            if total >= threshold.max(4) {
                let final_url = probe.get_url().to_owned();
                let validator = validator.to_owned();
                drop(probe);
                match fetch_ranges(&final_url, destination, total, &validator, &mut progress) {
                    Ok(()) => return Ok(()),
                    Err(Error::Network(_)) => progress(0, None),
                    Err(error) => return Err(error),
                }
            }
        }
    }
    download(url, destination, limit, progress)
}

fn fetch_ranges(
    url: &str,
    destination: &Path,
    total: u64,
    validator: &str,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    const PARTS: usize = 4;
    let file = crate::at(destination, File::create(destination))?;
    crate::at(destination, file.set_len(total))?;
    drop(file);
    progress(0, Some(total));
    thread::scope(|scope| {
        let (send, receive) = mpsc::channel();
        let workers = (0..PARTS)
            .map(|part| {
                let send = send.clone();
                scope.spawn(move || {
                    let start = total * part as u64 / PARTS as u64;
                    let end = total * (part + 1) as u64 / PARTS as u64 - 1;
                    let length = end - start + 1;
                    let response = agent()
                        .get(url)
                        .set("Accept-Encoding", "identity")
                        .set("Range", &format!("bytes={start}-{end}"))
                        .set("If-Match", validator)
                        .call()
                        .map_err(|error| map(error, url))?;
                    if response.status() != 206
                        || response.get_url() != url
                        || response.header("Content-Range")
                            != Some(&format!("bytes {start}-{end}/{total}"))
                        || response.header("ETag") != Some(validator)
                        || response
                            .header("Content-Length")
                            .and_then(|value| value.parse().ok())
                            != Some(length)
                        || response.header("Transfer-Encoding").is_some()
                        || response
                            .header("Content-Encoding")
                            .is_some_and(|value| value != "identity")
                    {
                        return Err(Error::Network(format!(
                            "{url}: archive changed or returned an invalid byte range"
                        )));
                    }
                    let mut file = crate::at(
                        destination,
                        OpenOptions::new().write(true).open(destination),
                    )?;
                    crate::at(destination, file.seek(SeekFrom::Start(start)))?;
                    transfer(
                        response,
                        url,
                        length,
                        |received, _| {
                            let _ = send.send((part, received));
                        },
                        |chunk| crate::at(destination, file.write_all(chunk)),
                    )
                })
            })
            .collect::<Vec<_>>();
        drop(send);
        let mut received = [0; PARTS];
        for (part, bytes) in receive {
            received[part] = bytes;
            progress(received.iter().sum(), Some(total));
        }
        for worker in workers {
            worker.join().expect("archive download worker panicked")?;
        }
        Ok(())
    })
}

fn transfer(
    response: ureq::Response,
    url: &str,
    limit: u64,
    mut progress: impl FnMut(u64, Option<u64>),
    mut write: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    // ureq removes Content-Length when it decodes gzip. A chunked response
    // also has no reliable total for the bytes returned by into_reader().
    let total = response
        .header("Transfer-Encoding")
        .is_none()
        .then(|| response.header("Content-Length")?.parse::<u64>().ok())
        .flatten();
    let too_large = || Error::Network(format!("{url}: response is too large"));
    if total.is_some_and(|total| total > limit) {
        return Err(too_large());
    }
    progress(0, total);
    let mut last_update = Instant::now();
    let mut reader = response.into_reader();
    let mut received = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Error::Network(format!("{url}: {error}"))),
        };
        received += count as u64;
        if received > limit {
            return Err(too_large());
        }
        write(&buffer[..count])?;
        if last_update.elapsed() >= Duration::from_millis(100) {
            progress(received, total);
            last_update = Instant::now();
        }
    }
    if total.is_some_and(|total| total != received) {
        return Err(Error::Network(format!("{url}: incomplete response")));
    }
    progress(received, total);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    #[test]
    fn reassembles_ranges_and_retries_if_the_revision_changes() {
        let data = b"0123456789abcdefghijklmnopqrstuvwxyz!";
        for change in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/archive.tgz", listener.local_addr().unwrap());
            let server = thread::spawn(move || {
                for _ in 0..if change { 6 } else { 5 } {
                    let (mut connection, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(&mut connection);
                    let (mut range, mut validator) = (None, None);
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                        if let Some((name, value)) = line.trim_end().split_once(": ") {
                            if name.eq_ignore_ascii_case("Range") {
                                range = Some(value.to_owned());
                            }
                            if name.eq_ignore_ascii_case("If-Match") {
                                validator = Some(value.to_owned());
                            }
                        }
                    }
                    if let Some(range) = range {
                        let (start, end) = range
                            .strip_prefix("bytes=")
                            .unwrap()
                            .split_once('-')
                            .unwrap();
                        let (start, end): (usize, usize) =
                            (start.parse().unwrap(), end.parse().unwrap());
                        if (start, end) != (0, 0) {
                            assert_eq!(validator.as_deref(), Some("\"original\""));
                        }
                        let etag = if change && start > 0 {
                            "changed"
                        } else {
                            "original"
                        };
                        write!(connection, "HTTP/1.1 206 Partial Content\r\nConnection: close\r\nContent-Range: bytes {start}-{end}/{}\r\nETag: \"{etag}\"\r\nContent-Length: {}\r\n\r\n", data.len(), end-start+1).unwrap();
                        let _ = connection.write_all(&data[start..=end]);
                    } else {
                        assert!(change);
                        write!(
                            connection,
                            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                            data.len()
                        )
                        .unwrap();
                        connection.write_all(data).unwrap();
                    }
                }
            });
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("archive");
            let mut history = Vec::new();
            download_with_ranges(&url, &path, 100, 4, |bytes, total| {
                history.push((bytes, total))
            })
            .unwrap();
            server.join().unwrap();
            assert_eq!(std::fs::read(path).unwrap(), data);
            assert_eq!(
                history.last(),
                Some(&(data.len() as u64, Some(data.len() as u64)))
            );
            assert_eq!(history.contains(&(0, None)), change);
            if !change {
                assert!(history.windows(2).all(|pair| pair[0].0 <= pair[1].0));
            }
        }
    }

    #[test]
    fn reports_byte_counts_with_and_without_content_length() {
        for (message, total) in [
            ("Content-Length: 5\r\n\r\nhello", Some(5)),
            (
                "Transfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
                None,
            ),
        ] {
            let response = format!("HTTP/1.1 200 OK\r\n{message}").parse().unwrap();
            let (mut bytes, mut updates) = (Vec::new(), Vec::new());
            transfer(
                response,
                "fixture",
                5,
                |received, total| updates.push((received, total)),
                |chunk| {
                    bytes.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(bytes, b"hello");
            assert_eq!(updates.first(), Some(&(0, total)));
            assert_eq!(updates.last(), Some(&(5, total)));
        }
    }

    #[test]
    fn rejects_oversized_or_truncated_bodies() {
        for (message, limit) in [
            ("Content-Length: 5\r\n\r\nhello", 4),
            (
                "Transfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
                4,
            ),
            ("Content-Length: 6\r\n\r\nhello", 6),
        ] {
            let response = format!("HTTP/1.1 200 OK\r\n{message}").parse().unwrap();
            let error = transfer(response, "fixture", limit, |_, _| {}, |_| Ok(())).unwrap_err();
            assert!(matches!(error, Error::Network(_)), "{error}");
        }
    }

    #[test]
    fn a_stall_after_headers_is_a_network_error_not_a_disk_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (release, held) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = BufReader::new(&stream);
            let mut line = String::new();
            while input.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nh")
                .unwrap();
            let _ = held.recv_timeout(Duration::from_secs(5));
        });
        let response = ureq::AgentBuilder::new()
            .timeout_read(Duration::from_millis(250))
            .build()
            .get(&url)
            .call()
            .unwrap();
        let mut initial = None;
        let result = transfer(
            response,
            &url,
            5,
            |received, total| {
                initial.get_or_insert((received, total));
            },
            |_| Ok(()),
        );
        release.send(()).unwrap();
        server.join().unwrap();
        assert_eq!(initial, Some((0, Some(5))));
        assert!(matches!(result, Err(Error::Network(message)) if message.starts_with(&url)));
    }
}
