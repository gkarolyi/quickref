#![allow(unused_crate_dependencies)]
//! Offline tests for provider metadata and Dash index conventions.

use quickref_core::{Library, remote};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
fn rejects_removed_providers_before_loading_metadata_or_downloading() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(temp.path()).unwrap();
    for provider in ["dash", "zeal"] {
        for error in [
            library.catalog(provider, true).unwrap_err(),
            library.versions(provider, "Go").unwrap_err(),
            library
                .install_docset_with_progress(provider, "Go", None, |_| {
                    panic!("unexpected install")
                })
                .unwrap_err(),
            library
                .install_docset(provider, "Go", Some("1.27"))
                .unwrap_err(),
        ] {
            assert_eq!(
                error.to_string(),
                format!("Unknown documentation source: {provider}")
            );
        }
    }
    assert!(!temp.path().join("cache").exists());
}

#[test]
fn devdocs_versions_are_selected_by_catalog_id() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(temp.path()).unwrap();
    let cache = temp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    fs::write(
        cache.join("devdocs-catalog.json"),
        r#"[{"name":"Ruby","slug":"ruby~4.0","release":"4.0.1"},{"name":"Ruby","slug":"ruby~3.2","version":"3.2"}]"#,
    )
    .unwrap();
    let versions = library.versions(remote::DEVDOCS, "ruby~4.0").unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].id, "ruby~4.0");
    assert_eq!(versions[0].label, "4.0.1");
    assert_eq!(versions[1].id, "ruby~3.2");
    let error = library
        .install_docset(remote::DEVDOCS, "ruby", Some("4.0"))
        .unwrap_err();
    assert!(error.to_string().contains("catalog ID"));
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
    let document = library.document(&hits[0].id, None).unwrap();
    assert_eq!(document.fragment.as_deref(), Some("Read"));
    assert!(document.html.contains("id=\"Read\""));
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
