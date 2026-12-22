//! Serial, single-origin HTTP transport for one website snapshot.
use super::check;
use crate::{Error, Result, invalid};
use std::{
    io::{self, Read},
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use url::{Host, Origin, Url};

const MAX_TOTAL: usize = 512 * 1024 * 1024;
const MAX_ROBOTS: usize = 512 * 1024;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(15);
const PACE: Duration = Duration::from_millis(200);
const GO_PACE: Duration = Duration::from_millis(1200);
const BACKOFF: &str = "Website requested backoff";
const POLL: Duration = Duration::from_millis(50);
const PRODUCT: &str = "QuickRef";
const USER_AGENT: &str = concat!(
    "QuickRef/",
    env!("CARGO_PKG_VERSION"),
    " (offline documentation browser)"
);

const RAILS_ROBOTS: &str = "https://api.rubyonrails.org/robots.txt";
const RAILS_REDIRECT: &str = "http://edgeapi.rubyonrails.org/robots.txt";
const RAILS_EDGE_ROBOTS: &str = "https://edgeapi.rubyonrails.org/robots.txt";

fn exhausted() -> Error {
    Error::CrawlStopped("Website download budget exhausted".into())
}

pub(super) struct Response {
    pub(super) url: Url,
    pub(super) bytes: Vec<u8>,
    pub(super) content_type: String,
    pub(super) aliases: Vec<Url>,
}

fn public(ip: IpAddr) -> bool {
    // Conservative IANA special-use exclusions. In particular, do not route
    // through mapped, translation or transition addresses.
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127 | 224.., ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
                | [168, 63, 129, 16]
        ),
        IpAddr::V6(ip) => {
            let [first, second, ..] = ip.segments();
            (0x2000..=0x3fff).contains(&first)
                && !matches!(
                    (first, second),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}

/// A syntactic preflight, not authorization: connection addresses are checked
/// separately, including all DNS results for an otherwise valid hostname.
pub(super) fn safe_url(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.as_str().len() > 4096
        || url.path().contains("//")
        || !safe_escapes(url.path())
    {
        return false;
    }
    match url.host() {
        Some(Host::Domain(name)) => {
            name.contains('.')
                && name.len() <= 253
                && name != "home.arpa"
                && ![".local", ".localhost", ".internal", ".home.arpa", ".onion"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
                && name.split('.').all(|s| {
                    !s.is_empty()
                        && s.len() <= 63
                        && !s.starts_with('-')
                        && !s.ends_with('-')
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        }
        Some(Host::Ipv4(ip)) => public(ip.into()),
        Some(Host::Ipv6(ip)) => public(ip.into()),
        None => false,
    }
}

fn safe_escapes(path: &str) -> bool {
    path.split('%').skip(1).all(|s| {
        let Some(byte) = s.get(..2).and_then(|s| u8::from_str_radix(s, 16).ok()) else {
            return false;
        };
        !byte.is_ascii_control() && !matches!(byte, b'/' | b'\\' | b'%' | b'.' | b'?' | b'#')
    }) && percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .is_ok()
}

fn pinned_resolver(host: String, addresses: Vec<SocketAddr>) -> Result<impl ureq::Resolver> {
    if addresses.is_empty()
        || addresses.len() > 64
        || addresses.iter().any(|a| a.port() != 443 || !public(a.ip()))
    {
        return Err(Error::Network(
            "Expected only public HTTPS addresses".into(),
        ));
    }
    // Keep the original URL for SNI, certificate verification and Host. Both
    // reconnects and pooled connections use only this snapshot of DNS.
    Ok(move |request: &str| {
        if request != host {
            return Err(io::Error::other("Unexpected website origin"));
        }
        Ok(addresses.clone())
    })
}

fn agent(url: &Url, cancelled: &dyn Fn() -> bool) -> Result<ureq::Agent> {
    let host = format!("{}:443", url.host_str().unwrap());
    // System DNS has no portable deadline. Only resolve on the worker: a
    // late answer after cancellation must never initiate an HTTP request.
    let (send, recv) = mpsc::channel();
    let name = host.clone();
    thread::Builder::new()
        .spawn(move || {
            let _ = send.send(name.to_socket_addrs().map(|a| a.take(65).collect()));
        })
        .map_err(|e| Error::Network(e.to_string()))?;
    let deadline = Instant::now() + TIMEOUT;
    let addresses = loop {
        check(cancelled)?;
        match recv.recv_timeout(POLL) {
            Ok(result) => break result.map_err(|e| Error::Network(format!("DNS: {e}")))?,
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            Err(_) => return Err(Error::Network("Website DNS lookup timed out".into())),
        }
    };
    Ok(ureq::AgentBuilder::new()
        .resolver(pinned_resolver(host, addresses)?)
        .https_only(true)
        .try_proxy_from_env(false)
        .redirects(0)
        .timeout_connect(Duration::from_secs(8))
        .timeout(TIMEOUT)
        .user_agent(USER_AGENT)
        .build())
}

pub(super) struct Network {
    agent: Option<ureq::Agent>,
    session: Session,
}

impl Network {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            agent: None,
            session: Session::new(),
        })
    }

    pub(super) fn get(
        &mut self,
        url: &Url,
        limit: usize,
        allowed: &dyn Fn(&Url) -> bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Response> {
        self.session
            .get(url, limit, allowed, cancelled, &mut |target| {
                // A publisher's delegated robots file must never share the
                // documentation origin's DNS pin or connection pool.
                let client = if target.origin() != url.origin() {
                    agent(target, cancelled)?
                } else {
                    if self.agent.is_none() {
                        self.agent = Some(agent(target, cancelled)?);
                    }
                    self.agent.clone().unwrap()
                };
                check(cancelled)?;
                match client.get(target.as_str()).call() {
                    Ok(response) | Err(ureq::Error::Status(_, response)) => Ok(response),
                    Err(error) => Err(Error::Network(error.to_string())),
                }
            })
    }
}

type Request<'a> = dyn FnMut(&Url) -> Result<ureq::Response> + 'a;

struct Session {
    origin: Option<Origin>,
    robots: Robots,
    remaining: usize,
    next: Instant,
    stopped: Option<String>,
}

impl Session {
    fn new() -> Self {
        Self {
            origin: None,
            robots: Robots::default(),
            remaining: MAX_TOTAL,
            next: Instant::now(),
            stopped: None,
        }
    }

    fn get(
        &mut self,
        url: &Url,
        limit: usize,
        allowed: &dyn Fn(&Url) -> bool,
        cancelled: &dyn Fn() -> bool,
        request: &mut Request<'_>,
    ) -> Result<Response> {
        check(cancelled)?;
        if let Some(message) = &self.stopped {
            return Err(Error::CrawlStopped(message.clone()));
        }
        let mut url = url.clone();
        url.set_fragment(None);
        if !safe_url(&url) || !allowed(&url) {
            return Err(invalid("Unsafe or out-of-scope website URL"));
        }
        if self.origin.is_none() {
            // Fail closed, including if a caller skips a failed asset and tries
            // another URL after robots.txt could not be loaded.
            self.stopped = Some("Website robots policy unavailable".into());
            self.origin = Some(url.origin());
            let mut robots = url.clone();
            robots.set_path("/robots.txt");
            let response = self.fetch(robots, MAX_ROBOTS, true, allowed, cancelled, request)?;
            self.robots = Robots::parse(&response.bytes)?;
            self.next = Instant::now() + self.robots.interval(&url);
            self.stopped = None;
        }
        self.fetch(url, limit, false, allowed, cancelled, request)
    }

    fn fetch(
        &mut self,
        mut url: Url,
        limit: usize,
        robots: bool,
        allowed: &dyn Fn(&Url) -> bool,
        cancelled: &dyn Fn() -> bool,
        request: &mut Request<'_>,
    ) -> Result<Response> {
        let mut aliases = Vec::new();
        let mut delegated = false;
        loop {
            check(cancelled)?;
            if !safe_url(&url)
                || (!delegated && self.origin.as_ref() != Some(&url.origin()))
                || !(robots && url.path() == "/robots.txt" || allowed(&url))
            {
                return Err(invalid("Unsafe or out-of-scope website URL"));
            }
            if !robots && !self.robots.permits(url.path()) {
                return Err(invalid(format!("Blocked by robots.txt: {url}")));
            }
            if self.remaining == 0 {
                return Err(exhausted());
            }
            while Instant::now() < self.next {
                thread::sleep(POLL.min(self.next.saturating_duration_since(Instant::now())));
                check(cancelled)?;
            }
            let start = Instant::now();
            let result = request(&url);
            // The first robots request also performs DNS resolution.
            self.next = if robots { Instant::now() } else { start } + self.robots.interval(&url);
            check(cancelled)?;
            let response = result?;
            let status = response.status();
            // Never retry or send additional requests during a server backoff,
            // including HTTP-date, invalid, or arbitrarily long Retry-After.
            if response.has("Retry-After") || matches!(status, 429 | 503) {
                let message = format!("{BACKOFF} (HTTP {status}): {url}");
                self.stopped = Some(message.clone());
                return Err(Error::CrawlStopped(message));
            }
            match status {
                301 | 302 | 303 | 307 | 308 => {
                    let location = response
                        .header("Location")
                        .ok_or_else(|| invalid("Missing redirect target"))?;
                    if delegated
                        || location.contains('\\')
                        || !safe_escapes(location.split('#').next().unwrap())
                    {
                        return Err(invalid("Unsafe website redirect"));
                    }
                    // Rails publishes a legacy HTTP Location. Permit only
                    // this exact robots delegation, over HTTPS, for one hop.
                    delegated = robots
                        && aliases.is_empty()
                        && status == 302
                        && url.as_str() == RAILS_ROBOTS
                        && location == RAILS_REDIRECT;
                    let mut target = url
                        .join(if delegated {
                            RAILS_EDGE_ROBOTS
                        } else {
                            location
                        })
                        .map_err(|_| invalid("Invalid website redirect"))?;
                    target.set_fragment(None);
                    if aliases.len() >= MAX_REDIRECTS || url == target || aliases.contains(&target)
                    {
                        return Err(invalid("Too many website redirects or redirect loop"));
                    }
                    aliases.push(url);
                    url = target;
                }
                404 | 410 if robots => {
                    return Ok(Response {
                        url,
                        aliases,
                        bytes: vec![],
                        content_type: String::new(),
                    });
                }
                200 => {
                    if response
                        .header("Content-Encoding")
                        .is_some_and(|s| !s.eq_ignore_ascii_case("identity"))
                    {
                        return Err(invalid("Unsupported website response encoding"));
                    }
                    let content_type = response.content_type().trim().to_ascii_lowercase();
                    let bytes = read_body(
                        response.into_reader(),
                        limit,
                        &mut self.remaining,
                        cancelled,
                    )?;
                    return Ok(Response {
                        url,
                        aliases,
                        bytes,
                        content_type,
                    });
                }
                _ => return Err(Error::Network(format!("{url}: HTTP {status}"))),
            }
        }
    }
}

// ureq removes Content-Length on gzip decoding. Count what we actually read,
// including bytes from failed or oversized responses that will be discarded.
fn read_body(
    mut reader: impl Read,
    limit: usize,
    remaining: &mut usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>> {
    let limit = limit.min(*remaining);
    let mut bytes = Vec::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        check(cancelled)?;
        let size = buffer.len().min(limit - bytes.len() + 1);
        let result = reader.read(&mut buffer[..size]);
        let count = result.map_err(|e| Error::Network(e.to_string()))?;
        if count > *remaining {
            *remaining = 0;
            return Err(exhausted());
        }
        *remaining = remaining.saturating_sub(count);
        check(cancelled)?;
        if count == 0 {
            return Ok(bytes);
        }
        if bytes.len() + count > limit {
            return Err(invalid("Website response is too large"));
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

struct Robots {
    rules: Vec<(String, bool)>,
    delay: Duration,
}

impl Default for Robots {
    fn default() -> Self {
        Self {
            rules: vec![],
            delay: PACE,
        }
    }
}

impl Robots {
    fn parse(bytes: &[u8]) -> Result<Self> {
        // A static site's catch-all may serve HTML at /robots.txt. Parse
        // recognizable records regardless of MIME; HTML alone adds no rules.
        let text = std::str::from_utf8(bytes).map_err(|_| invalid("Non-UTF-8 robots.txt"))?;
        let mut wildcard = Self::default();
        let mut specific = None;
        let mut applies = false;
        let mut explicit = false;
        let mut started = false;
        for line in text.trim_start_matches('\u{feff}').split(['\r', '\n']) {
            let Some((name, value)) = line.split('#').next().unwrap().split_once(':') else {
                continue;
            };
            let value = value.trim();
            let name = name.trim().to_ascii_lowercase();
            if name == "user-agent" {
                if started {
                    applies = false;
                    explicit = false;
                    started = false;
                }
                explicit |= value.eq_ignore_ascii_case(PRODUCT);
                applies |= value == "*" || explicit;
                continue;
            }
            if !matches!(name.as_str(), "allow" | "disallow" | "crawl-delay") {
                continue;
            }
            started = true;
            if !applies {
                continue;
            }
            let group = if explicit {
                specific.get_or_insert_with(Self::default)
            } else {
                &mut wildcard
            };
            if name == "crawl-delay" {
                if let Ok(seconds) = value.parse::<f64>() {
                    let delay = Duration::try_from_secs_f64(seconds)
                        .ok()
                        .filter(|delay| *delay <= TIMEOUT)
                        .ok_or_else(|| {
                            invalid("robots.txt crawl delay exceeds website request deadline")
                        })?;
                    group.delay = group.delay.max(delay);
                }
            } else if !value.is_empty() {
                group.rules.push((normalize(value), name == "allow"));
            }
        }
        Ok(specific.unwrap_or(wildcard))
    }

    fn interval(&self, url: &Url) -> Duration {
        if url.host_str() == Some("pkg.go.dev") {
            self.delay.max(GO_PACE)
        } else {
            self.delay
        }
    }

    fn permits(&self, path: &str) -> bool {
        let path = normalize(path);
        self.rules
            .iter()
            .filter(|(pattern, _)| matches_rule(pattern, &path))
            .map(|(pattern, allow)| (pattern.len(), *allow))
            .max()
            .is_none_or(|(_, allow)| allow)
    }
}

// Compare unreserved escapes as their literal ASCII and UTF-8 as escaped
// octets. Do not turn an escaped '*' or '$' in a rule into a metacharacter.
fn normalize(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let mut bytes = value.as_bytes();
    while let Some((&b, rest)) = bytes.split_first() {
        bytes = rest;
        if b == b'%'
            && let Some(hex) = rest.get(..2).and_then(|s| std::str::from_utf8(s).ok())
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            bytes = &rest[2..];
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(byte as char);
            } else {
                write!(out, "%{byte:02X}").unwrap();
            }
        } else if b.is_ascii_graphic() {
            out.push(b as char);
        } else {
            write!(out, "%{b:02X}").unwrap();
        }
    }
    out
}

fn matches_rule(rule: &str, path: &str) -> bool {
    let exact = rule.ends_with('$');
    let mut parts = rule.strip_suffix('$').unwrap_or(rule).split('*');
    let Some(mut rest) = path.strip_prefix(parts.next().unwrap()) else {
        return false;
    };
    if exact {
        let Some(end) = parts.next_back() else {
            return rest.is_empty();
        };
        let Some(middle) = rest.strip_suffix(end) else {
            return false;
        };
        rest = middle;
    }
    for part in parts {
        let Some((_, next)) = rest.split_once(part) else {
            return false;
        };
        rest = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, read::GzDecoder, write::GzEncoder};
    use std::{cell::Cell, io::Write};
    use ureq::Resolver;

    fn seed() -> Url {
        Url::parse("https://docs.example.org/guide/start").unwrap()
    }

    fn allowed(url: &Url) -> bool {
        url.path().starts_with("/guide/")
    }

    fn cached() -> Session {
        let mut session = Session::new();
        session.origin = Some(seed().origin());
        session.robots.delay = Duration::ZERO;
        session
    }

    fn redirect(to: &str) -> Result<ureq::Response> {
        Ok(format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n\r\n")
            .parse()
            .unwrap())
    }

    #[test]
    fn only_public_https_and_unambiguous_paths() {
        for bad in [
            "http://docs.example.org/",
            "https://user:pass@docs.example.org/",
            "https://docs.example.org:8443/",
            "https://docs.example.org/?next=",
            "https://localhost/",
            "https://loop.local/",
            "https://2130706433/",
            "https://[::1]/",
            "https://[::ffff:192.168.0.1]/",
            "https://docs.example.org/a%5Cb",
            "https://docs.example.org/%2Fetc",
            "https://docs.example.org/%252e%252e",
            "https://docs.example.org/%80",
            "https://docs.example.org/%0D",
            "https://docs.example.org/%",
        ] {
            assert!(!safe_url(&Url::parse(bad).unwrap()), "{bad}");
        }
        assert!(safe_url(&seed().join("A%20B/日本語/").unwrap()));
    }

    #[test]
    fn resolver_rejects_mixed_answers_and_pins_every_reconnect() {
        let host = "docs.example.org:443";
        let addresses = vec![
            "8.8.8.8:443".parse().unwrap(),
            "[2606:4700:4700::1111]:443".parse().unwrap(),
        ];
        assert!(pinned_resolver(host.into(), vec![]).is_err());
        for bad in [
            "0.0.0.0",
            "127.0.0.8",
            "169.254.169.254",
            "10.1.2.3",
            "100.75.0.1",
            "172.31.0.1",
            "192.0.2.1",
            "198.19.1.1",
            "240.1.2.3",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
            "64:ff9b::a00:1",
            "2002:7f00:1::",
            "2001:db8::1",
            "3fff::1",
        ] {
            let mut mixed = addresses.clone();
            mixed.push(SocketAddr::new(bad.parse().unwrap(), 443));
            assert!(pinned_resolver(host.into(), mixed).is_err(), "{bad}");
        }
        let resolver = pinned_resolver(host.into(), addresses.clone()).unwrap();
        assert_eq!(resolver.resolve(host).unwrap(), addresses);
        assert_eq!(resolver.resolve(host).unwrap(), addresses);
        assert!(resolver.resolve("docs.example.org:80").is_err());
        assert!(resolver.resolve("other.example.org:443").is_err());
    }

    #[test]
    fn robots_merges_matching_groups_and_applies_longest_rule() {
        let policy = Robots::parse("User-agent: *\nDisallow: /\nUSER-AGENT: quickref\nUser-agent: other\nDisallow: /guide/*/draft$ # comment\nCrawl-delay: 0.75\nUser-agent: QuickRef\nAllow: /guide/public/draft$\nDisallow: /café\nDisallow: /tie\nAllow: /tie".as_bytes()).unwrap();
        assert_eq!(policy.delay, Duration::from_millis(750));
        assert!(!policy.permits("/guide/x/draft"));
        assert!(!policy.permits("/%67uide/x/draft"));
        assert!(policy.permits("/guide/x/draft/"));
        assert!(policy.permits("/guide/public/draft"));
        assert!(policy.permits("/tie"));
        assert!(!policy.permits("/caf%c3%a9"));
        assert!(Robots::parse(b"User-agent: *\nCrawl-delay: 99999").is_err());
    }

    #[test]
    fn only_the_exact_rails_robots_delegation_upgrades_to_https() {
        let rails = Url::parse("https://api.rubyonrails.org/guide/start").unwrap();
        let mut requests = Vec::new();
        let mut session = Session::new();
        session
            .get(&rails, 64, &allowed, &|| false, &mut |url| {
                requests.push(url.to_string());
                match url.as_str() {
                    RAILS_ROBOTS => redirect(RAILS_REDIRECT),
                    RAILS_EDGE_ROBOTS => Ok(ureq::Response::new(404, "Missing", "").unwrap()),
                    _ if url == &rails => Ok(ureq::Response::new(200, "OK", "page").unwrap()),
                    _ => panic!("unexpected request: {url}"),
                }
            })
            .unwrap();
        assert_eq!(requests, [RAILS_ROBOTS, RAILS_EDGE_ROBOTS, rails.as_str()]);
        for (source, location) in [
            (seed(), RAILS_REDIRECT),
            (rails.clone(), "http://edgeapi.rubyonrails.org/other"),
            (
                rails.clone(),
                "http://edgeapi.rubyonrails.org/robots.txt?query",
            ),
            (rails.clone(), RAILS_EDGE_ROBOTS),
        ] {
            let mut calls = 0;
            assert!(
                Session::new()
                    .get(&source, 64, &allowed, &|| false, &mut |_| {
                        calls += 1;
                        redirect(location)
                    })
                    .is_err()
            );
            assert_eq!(calls, 1);
        }
        let mut calls = 0;
        assert!(
            Session::new()
                .get(&rails, 64, &allowed, &|| false, &mut |_| {
                    calls += 1;
                    redirect(if calls == 1 {
                        RAILS_REDIRECT
                    } else {
                        rails.as_str()
                    })
                })
                .is_err()
        );
        assert_eq!(calls, 2);
    }

    #[test]
    fn robots_html_fallback_is_cached_and_redirect_aliases_exclude_fragments() {
        let mut session = Session::new();
        let mut requests = Vec::new();
        let mut request = |url: &Url| {
            requests.push(url.path().to_owned());
            match url.path() {
                "/robots.txt" => {
                    Ok(ureq::Response::new(200, "OK", "<html>not found</html>").unwrap())
                }
                "/guide/start" => redirect("final/#here"),
                "/guide/final/" => Ok(
                    "HTTP/1.1 200 OK\r\nContent-Type: Text/HTML; charset=utf-8\r\n\r\npage"
                        .parse()
                        .unwrap(),
                ),
                _ => panic!("unexpected request: {url}"),
            }
        };
        let result = session
            .get(
                &seed().join("#top").unwrap(),
                4,
                &allowed,
                &|| false,
                &mut request,
            )
            .unwrap();
        assert_eq!(result.url, seed().join("final/").unwrap());
        assert_eq!(result.aliases, [seed()]);
        assert_eq!(result.bytes, b"page");
        assert_eq!(result.content_type, "text/html");
        assert_eq!(
            session.remaining,
            MAX_TOTAL - 4 - "<html>not found</html>".len()
        );
        session
            .get(&result.url, 4, &allowed, &|| false, &mut request)
            .unwrap();
        assert_eq!(
            requests,
            [
                "/robots.txt",
                "/guide/start",
                "/guide/final/",
                "/guide/final/"
            ]
        );
    }

    #[test]
    fn oversized_last_response_is_fatal_if_it_exhausts_the_session_budget() {
        let mut remaining = 4;
        let result = read_body(&b"12345"[..], 16, &mut remaining, &|| false);
        assert!(matches!(result, Err(Error::CrawlStopped(_))));
        assert_eq!(remaining, 0);
    }

    #[test]
    fn only_pkg_go_dev_uses_the_longer_minimum_interval() {
        let go = Url::parse("https://pkg.go.dev/robots.txt").unwrap();
        let policy = Robots::default();
        assert_eq!(policy.interval(&go), Duration::from_millis(1200));
        assert_eq!(
            policy.interval(&go.join("/std").unwrap()),
            Duration::from_millis(1200)
        );
        assert_eq!(policy.interval(&seed()), Duration::from_millis(200));
        let policy = Robots::parse(b"User-agent: *\nCrawl-delay: 2").unwrap();
        assert_eq!(policy.interval(&go), Duration::from_secs(2));
    }

    #[test]
    fn backoff_is_distinct_from_ordinary_network_failures() {
        for status in [429, 503, 404] {
            let mut session = cached();
            let result = session.get(&seed(), 64, &allowed, &|| false, &mut |_| {
                Ok(ureq::Response::new(status, "Error", "").unwrap())
            });
            assert_eq!(matches!(result, Err(Error::CrawlStopped(_))), status != 404);
            if status != 404 {
                let again = session.get(&seed(), 64, &allowed, &|| false, &mut |_| panic!());
                assert!(matches!(again, Err(Error::CrawlStopped(_))));
            }
        }
    }

    #[test]
    fn no_request_after_robots_failure_or_server_backoff() {
        for response in [
            "HTTP/1.1 403 Denied\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\nUser-agent: *\nDisallow: /guide/",
            "HTTP/1.1 302 Found\r\nLocation: /out-of-scope\r\n\r\n",
            "HTTP/1.1 500 Error\r\n\r\n",
        ] {
            let mut session = Session::new();
            assert!(
                session
                    .get(&seed(), 64, &allowed, &|| false, &mut |url| {
                        assert_eq!(url.path(), "/robots.txt");
                        Ok(response.parse().unwrap())
                    })
                    .is_err()
            );
            assert!(
                session
                    .get(&seed(), 64, &allowed, &|| false, &mut |_| panic!())
                    .is_err()
            );
        }
        let mut session = cached();
        assert!(
            session
                .get(&seed(), 64, &allowed, &|| false, &mut |_| Ok(
                    "HTTP/1.1 302 Found\r\nRetry-After: 15\r\nLocation: next\r\n\r\n"
                        .parse()
                        .unwrap()
                ))
                .is_err()
        );
        assert!(
            session
                .get(&seed(), 64, &allowed, &|| false, &mut |_| panic!())
                .is_err()
        );
    }

    #[test]
    fn each_redirect_rechecks_policy_before_sending() {
        for target in [
            "../outside",
            "//other.example.org/guide/page",
            "http://docs.example.org/guide/page",
            "//127.0.0.1/guide/page",
            "page?variant",
            "%2e%2e/guide/page",
            "private",
            "#cycle",
        ] {
            let mut session = cached();
            session.robots.rules.push(("/guide/private".into(), false));
            let mut calls = 0;
            let result = session.get(&seed(), 64, &allowed, &|| false, &mut |_| {
                calls += 1;
                redirect(target)
            });
            assert!(result.is_err(), "{target}");
            assert_eq!(calls, 1, "{target}");
        }
        let mut calls = 0;
        assert!(
            cached()
                .get(&seed(), 64, &allowed, &|| false, &mut |_| {
                    calls += 1;
                    redirect(&calls.to_string())
                })
                .is_err()
        );
        assert_eq!(calls, MAX_REDIRECTS + 1);
    }

    #[test]
    fn decoded_limit_charges_failed_reads_to_the_total() {
        let mut gzip = GzEncoder::new(vec![], Compression::fast());
        gzip.write_all(&[b'a'; 100_000]).unwrap();
        let compressed = gzip.finish().unwrap();
        assert!(compressed.len() < 1024);
        let mut remaining = 1026;
        assert!(
            read_body(
                GzDecoder::new(&compressed[..]),
                1024,
                &mut remaining,
                &|| false
            )
            .is_err()
        );
        assert_eq!(remaining, 1);
        assert!(read_body(&b"ab"[..], 10, &mut remaining, &|| false).is_err());
        assert_eq!(remaining, 0);
        let mut session = cached();
        session.remaining = 0;
        assert!(
            session
                .get(&seed(), 64, &allowed, &|| false, &mut |_| panic!())
                .is_err()
        );
    }

    #[test]
    fn cancellation_before_dns_or_during_a_body_stops_the_download() {
        let result = Network::new().unwrap().get(&seed(), 20, &allowed, &|| true);
        assert!(matches!(result, Err(Error::Invalid(s)) if s == "Import cancelled"));
        let calls = Cell::new(0);
        let mut remaining = 100_000;
        let result = read_body(io::repeat(1), 100_000, &mut remaining, &|| {
            calls.set(calls.get() + 1);
            calls.get() == 2
        });
        assert!(matches!(result, Err(Error::Invalid(s)) if s == "Import cancelled"));
        assert!(remaining > 0 && remaining < 100_000);
    }
}
