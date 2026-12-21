use quickref_core::Library;
use std::fs;

#[test]
fn scope_before_limit_and_remove_one_copy() {
    let profile = tempfile::tempdir().unwrap();
    let original = tempfile::tempdir().unwrap();
    let pack = original.path();
    fs::create_dir(pack.join("pages")).unwrap();
    fs::write(pack.join("pages/api.html"), "<h1 id='root'>API</h1>").unwrap();
    let mut library = Library::open(profile.path()).unwrap();
    for version in ["1", "2"] {
        fs::write(pack.join("manifest.json"), format!(r#"{{"format_version":1,"id":"api","name":"API","version":"{version}","attribution":"Example"}}"#)).unwrap();
        let entries = (0..50).map(|i|serde_json::json!({"name":format!("item{version}{i:02}"),"kind":"Function","target":"api.html#root"})).collect::<Vec<_>>();
        fs::write(
            pack.join("symbols.json"),
            serde_json::to_vec(&entries).unwrap(),
        )
        .unwrap();
        library.import(pack).unwrap();
    }
    let hits = library.search_version("item", "api", "2").unwrap();
    assert_eq!(hits.len(), 40);
    assert!(hits.iter().all(|h| h.version == "2"));
    let id = &hits[0].id;
    library.remove_version("api", "1").unwrap();
    assert!(library.remove_version("api", "1").is_err());
    assert!(library.search_version("", "api", "1").unwrap().is_empty());
    assert_eq!(library.symbol_source(id).unwrap().version, "2");
    assert!(library.document(id).is_ok());
    assert_eq!(
        fs::read_dir(profile.path().join("content"))
            .unwrap()
            .count(),
        1
    );
    assert!(pack.join("pages/api.html").is_file());
}
