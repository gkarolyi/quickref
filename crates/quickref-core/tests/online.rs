#![allow(unused_crate_dependencies)]
//! End to end checks against the live documentation sources.
//!
//! These tests download real documentation and therefore need a network
//! connection. They are ignored by default; run them with
//! `cargo test -p quickref-core --test online -- --ignored`.

use quickref_core::{Library, remote};

fn library(root: &std::path::Path) -> Library {
    Library::open(root).unwrap()
}

#[test]
#[ignore = "needs a network connection"]
fn installs_the_devdocs_go_documentation() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = library(&temp.path().join("app"));
    let source = library
        .install_docset(remote::DEVDOCS, "go", None)
        .expect("devdocs.io Go documentation");
    assert_eq!(source.name, "Go");
    let hits = library.search("http.Get", None).unwrap();
    assert!(!hits.is_empty(), "no symbols were indexed");
    let document = library.document(&hits[0].id).unwrap();
    assert!(document.url.starts_with("data:text/html;base64,"));
}

#[test]
#[ignore = "needs a network connection"]
fn installs_and_opens_devdocs_rails() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = library(&temp.path().join("app"));
    let catalog = library.catalog(remote::DEVDOCS, false).unwrap();
    let rails = catalog
        .iter()
        .find(|docset| docset.name == "Ruby on Rails")
        .unwrap();
    let versions = library.versions(remote::DEVDOCS, &rails.id).unwrap();
    assert!(versions.iter().any(|version| version.id == rails.id));
    let source = library
        .install_docset(remote::DEVDOCS, &rails.id, None)
        .unwrap();
    let hits = library
        .search("ActiveRecord::Base", Some(&source.id))
        .unwrap();
    let hit = hits
        .iter()
        .find(|hit| hit.name == "ActiveRecord::Base")
        .unwrap();
    assert!(
        library
            .document(&hit.id)
            .unwrap()
            .url
            .starts_with("data:text/html;base64,")
    );
}

#[test]
#[ignore = "needs a network connection"]
fn installs_the_dash_ruby_documentation() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = library(&temp.path().join("app"));
    let catalog = library.catalog(remote::DASH, false).unwrap();
    assert!(catalog.iter().any(|docset| docset.id == "Ruby_3"));
    let versions = library.versions(remote::DASH, "Ruby_3").unwrap();
    assert!(!versions.is_empty());
    assert!(versions.iter().all(|version| version.id.starts_with("3.")));
    let source = library
        .install_docset(remote::DASH, "Ruby_3", None)
        .expect("Dash Ruby documentation");
    assert_eq!(source.name, "Ruby 3");
    assert_eq!(source.version, versions[0].id);
    let hits = library.search("Array", Some(&source.id)).unwrap();
    assert!(!hits.is_empty(), "no symbols were indexed");
}
