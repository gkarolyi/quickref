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
    {
        let reader = Library::open_read_only(profile.path()).unwrap().unwrap();
        let short = reader.search_picker("T", None).unwrap();
        assert_eq!(short.len(), 40);
        assert_eq!(short[0].hit.name, "item100");
        assert_eq!(short[0].ranges, [1..2]);
        let fuzzy = reader.search_picker("itm247", None).unwrap();
        assert_eq!(fuzzy.len(), 1);
        assert_eq!(fuzzy[0].hit.name, "item247");
        assert_eq!(fuzzy[0].ranges, [0..2, 3..7]);
        assert!(reader.search_picker("tti", None).unwrap().is_empty());
    }
    let hits = library.search_version("item", "api", "2").unwrap();
    assert_eq!(hits.len(), 40);
    assert!(hits.iter().all(|h| h.version == "2"));
    let sources = library.sources().unwrap();
    let scope = sources.iter().find(|s| s.version == "2").unwrap();
    let scoped = library.search_picker("itm", Some(scope)).unwrap();
    assert_eq!(scoped.len(), 40);
    assert!(scoped.iter().all(|m| m.hit.version == "2"));
    assert_eq!(scoped[0].ranges, [0..2, 3..4]);
    let exact = library.search_picker("API:item247", None).unwrap();
    assert_eq!(exact[0].hit.name, "item247");
    assert_eq!(exact[0].ranges, [0..7]);
    assert!(
        library
            .search_picker("API:item247", Some(scope))
            .unwrap()
            .is_empty()
    );
    let id = &hits[0].id;
    let old_id = library.search_version("item100", "api", "1").unwrap()[0]
        .id
        .clone();
    library.remember_picker_scope(scope).unwrap();
    library.remember_picker_symbol(id).unwrap();
    library.remember_picker_symbol(&old_id).unwrap();
    assert_eq!(library.picker_recents(None).unwrap()[0].hit.id, old_id);
    assert_eq!(library.picker_recents(Some(scope)).unwrap()[0].hit.id, *id);
    library.remove_version("api", "1").unwrap();
    assert_eq!(library.picker_scope().unwrap().unwrap().version, "2");
    let recents = library.picker_recents(None).unwrap();
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].hit.id, *id);
    assert!(library.remove_version("api", "1").is_err());
    assert!(library.search_version("", "api", "1").unwrap().is_empty());
    assert_eq!(library.symbol_source(id).unwrap().version, "2");
    assert!(library.document(id, None).is_ok());
    assert_eq!(
        fs::read_dir(profile.path().join("content"))
            .unwrap()
            .count(),
        1
    );
    assert!(pack.join("pages/api.html").is_file());
}

#[test]
fn an_existing_library_never_reuses_removed_symbol_ids() {
    let profile = tempfile::tempdir().unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut library = Library::open(profile.path()).unwrap();
    let orbit = library.import(&fixtures.join("orbit.quickref")).unwrap();
    let id = library.search("rotate", None).unwrap()[0].id.clone();
    drop(library);

    // Simulate an index created before IDs were reserved across removals.
    rusqlite::Connection::open(profile.path().join("library.sqlite3"))
        .unwrap()
        .execute("DROP TABLE symbol_sequence", [])
        .unwrap();
    let mut library = Library::open(profile.path()).unwrap();
    assert!(library.document(&id, None).is_ok());
    library.remove_version(&orbit.id, &orbit.version).unwrap();
    drop(library);
    let mut library = Library::open(profile.path()).unwrap();
    library.import(&fixtures.join("rust.quickref")).unwrap();
    assert!(library.document(&id, None).is_err());
}

#[test]
fn simultaneous_imports_publish_only_one_copy() {
    let profile = tempfile::tempdir().unwrap();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/orbit.quickref");
    let barrier = std::sync::Barrier::new(2);
    let import = || {
        let mut library = Library::open(profile.path()).unwrap();
        barrier.wait();
        library.import(&fixture)
    };
    let (first, second) = std::thread::scope(|scope| {
        let worker = scope.spawn(import);
        (import(), worker.join().unwrap())
    });
    let error = match (first, second) {
        (Ok(_), Err(error)) | (Err(error), Ok(_)) => error,
        other => panic!("expected one successful import, got {other:?}"),
    };
    assert!(error.to_string().contains("already installed"));
    let library = Library::open(profile.path()).unwrap();
    assert_eq!(library.sources().unwrap().len(), 1);
    let id = &library.search("rotate", None).unwrap()[0].id;
    assert!(library.document(id, None).is_ok());
    assert_eq!(
        fs::read_dir(profile.path().join("content"))
            .unwrap()
            .count(),
        1
    );
}
