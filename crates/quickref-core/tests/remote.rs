#![allow(unused_crate_dependencies)]
//! Offline tests for provider metadata and Dash index conventions.

use quickref_core::{Library, remote};
use std::{
    fs,
    path::{Path, PathBuf},
};

const GO_FEED: &str = r#"<entry>
    <version>1.27.4</version>
    <ios_version>1</ios_version>
    <url>http://sanfrancisco.kapeli.com/feeds/Go.tgz</url>
    <url>http://tokyo.kapeli.com/feeds/Go.tgz</url>
    <other-versions>
        <version><name>1.27.4</name></version>
        <version><name>1.26.5</name></version>
        <version><name>1.25.6</name></version>
    </other-versions>
</entry>"#;

#[test]
fn reads_the_version_and_mirrors_of_a_dash_feed() {
    let feed = remote::parse_feed(GO_FEED);
    assert_eq!(feed.latest, "1.27.4");
    assert_eq!(feed.versions, ["1.27.4", "1.26.5", "1.25.6"]);
    assert_eq!(feed.urls.len(), 2);
    assert!(feed.urls[0].ends_with("/feeds/Go.tgz"));
}

#[test]
fn a_feed_without_a_version_is_not_a_catalog() {
    let feed = remote::parse_feed("<entry><url>http://example.org/Go.tgz</url></entry>");
    assert_eq!(feed.latest, "");
    assert!(feed.versions.is_empty());
}

#[test]
fn a_null_version_in_zeal_metadata_does_not_break_the_catalog() {
    let temp = tempfile::tempdir().unwrap();
    let library = Library::open(temp.path()).unwrap();
    let cache = temp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    fs::write(
        cache.join("dash-manifest.json"),
        r#"{"Sample":{"title":"Sample"}}"#,
    )
    .unwrap();
    fs::write(
        cache.join("dash-catalog.json"),
        r#"[{"name":"Sample","title":"Sample","versions":[null,"3.2"]}]"#,
    )
    .unwrap();
    let catalog = library.catalog(remote::DASH, false).unwrap();
    assert_eq!(catalog[0].version, "3.2");
}

#[test]
fn devdocs_slugs_become_stable_source_names() {
    assert_eq!(remote::devdocs_source_id("ruby~4.0"), "ruby-4.0");
    assert_eq!(remote::devdocs_source_id("go"), "go");
    assert_eq!(remote::devdocs_source_id("C++"), "c");
    assert_eq!(remote::devdocs_source_id(""), "docset");
}

#[test]
fn devdocs_pages_stay_inside_the_pack() {
    assert_eq!(
        remote::devdocs_page("hash/adler32/index").as_deref(),
        Some("hash/adler32/index.html")
    );
    assert_eq!(remote::devdocs_page("../escape"), None);
}

#[test]
fn devdocs_symbols_point_at_the_page_and_anchor() {
    let index: remote::DevDocsIndex = serde_json::from_str(
        r#"{"entries":[
            {"name":"adler32.Checksum()","path":"hash/adler32/index#Checksum","type":"hash"},
            {"name":"adler32.New()","path":"hash/adler32/index","type":"hash"},
            {"name":"escape","path":"../outside#Bad","type":"hash"}
        ]}"#,
    )
    .unwrap();
    let symbols = remote::devdocs_symbols(&index);
    assert_eq!(symbols.len(), 2);
    assert_eq!(symbols[0].target, "hash/adler32/index.html#Checksum");
    assert_eq!(symbols[0].kind, "hash");
    assert_eq!(symbols[1].target, "hash/adler32/index.html");
}

/// Build a small docset that uses the Dash search index conventions.
fn dash_docset(root: &Path) -> PathBuf {
    let docset = root.join("Sample.docset");
    let resources = docset.join("Contents/Resources");
    let documents = resources.join("Documents/pkg.go.dev");
    fs::create_dir_all(&documents).unwrap();
    fs::write(
        docset.join("Contents/Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>sample</string>
    <key>CFBundleName</key><string>Sample</string>
    <key>CFBundleShortVersionString</key><string>9.9</string>
</dict>
</plist>"#,
    )
    .unwrap();
    fs::write(
        documents.join("net@go1.27.html"),
        "<html><body><h2 id=\"Read\">func Read()</h2><h2 id=\"DB.QueryRow\">type DB</h2></body></html>",
    )
    .unwrap();
    let index = resources.join("docSet.dsidx");
    let db = rusqlite::Connection::open(&index).unwrap();
    db.execute_batch(
        "CREATE TABLE searchIndex(id INTEGER PRIMARY KEY, name TEXT, type TEXT, path TEXT);
         INSERT INTO searchIndex VALUES
           (1, 'net', 'Package', 'pkg.go.dev/net@go1.27.html'),
           (2, 'net.Read', 'Function', '<dash_entry_name=Read><dash_entry_originalName=net.Read>pkg.go.dev/net@go1.27.html#//dash_ref_Read/Function/Read/0'),
           (3, 'net.DB.QueryRow', 'Method', '<dash_entry_name=DB%2EQueryRow><dash_entry_originalName=net.DB.QueryRow>pkg.go.dev/net@go1.27.html#//dash_ref_DB%2EQueryRow/Method/DB.QueryRow/0');",
    )
    .unwrap();
    docset
}

#[test]
fn imports_a_dash_docset_with_dash_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let docset = dash_docset(temp.path());
    let mut library = Library::open(&temp.path().join("app")).unwrap();
    let source = library.import(&docset).unwrap();
    assert_eq!(source.name, "Sample");
    assert_eq!(source.version, "9.9");
    let hits = library.search("read", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "net.Read");
    let document = library.document(&hits[0].id).unwrap();
    let (body, fragment) = document
        .url
        .strip_prefix("data:text/html;base64,")
        .unwrap()
        .split_once('#')
        .unwrap();
    assert_eq!(fragment, "Read");
    let body = String::from_utf8(
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, body).unwrap(),
    )
    .unwrap();
    assert!(body.contains("id=\"Read\""));
}

#[test]
fn imports_a_compressed_dash_bundle() {
    let temp = tempfile::tempdir().unwrap();
    let docset = dash_docset(temp.path());
    let path = temp.path().join("Sample.tgz");
    let gzip = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::fast(),
    );
    let mut tar = tar::Builder::new(gzip);
    tar.append_dir_all("Sample.docset", docset).unwrap();
    tar.into_inner().unwrap().finish().unwrap();

    let mut library = Library::open(&temp.path().join("app")).unwrap();
    let source = library.import(&path).unwrap();
    assert_eq!(source.name, "Sample");
    assert_eq!(
        library
            .browse(&source.id, &source.version, 0)
            .unwrap()
            .entries
            .len(),
        3
    );
}

#[test]
fn rejects_zip_entries_outside_the_pack() {
    use std::io::Write;

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("invalid.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file("../outside.html", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"outside").unwrap();
    zip.finish().unwrap();

    let mut library = Library::open(&temp.path().join("app")).unwrap();
    assert!(
        library
            .import(&path)
            .unwrap_err()
            .to_string()
            .contains("unsafe path")
    );
    assert!(library.sources().unwrap().is_empty());
}
