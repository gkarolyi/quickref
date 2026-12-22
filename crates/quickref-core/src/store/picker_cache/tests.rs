use super::*;
use rusqlite::params;

fn compare(cache: &mut PickerCache, reader: &Library, query: &str, scope: Option<&Source>) {
    let ordered = |results: Vec<SymbolMatch>| {
        results
            .into_iter()
            .map(|m| (m.hit.id, m.ranges))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ordered(cache.search(reader, query, scope).unwrap()),
        ordered(reader.search_picker(query, scope).unwrap()),
        "{query:?}"
    );
}

#[test]
fn cached_edits_match_sqlite_order_scope_and_highlights() {
    let profile = tempfile::tempdir().unwrap();
    let mut writer = Library::open(profile.path()).unwrap();
    let tx = writer.db.transaction().unwrap();
    // Insert in reverse tie-break order, spanning several complete bitsets
    // plus a partial one. The last item can't fit in the first 40 for `a`.
    for (key, slug, version) in [(8, "z", "1"), (4, "api", "2"), (2, "api", "1")] {
        tx.execute(
            "INSERT INTO sources VALUES (?1,?2,'Shared',?3,'test',?4)",
            params![key, slug, version, format!("pack-{key}")],
        )
        .unwrap();
        for name in (0..80).map(|n| format!("a{n:02}")).chain(
            [
                "HTTPServer::get",
                "GET",
                "get",
                "get",
                "İtem::Écho",
                "Σ::ΟΣ",
                "Key",
                "aVeryLongUniqueZ",
            ]
            .map(String::from),
        ) {
            tx.execute("INSERT INTO symbols(source_key,name,folded,kind,page) VALUES (?1,?2,?3,'Method','api.html')",
                params![key, name, name.to_lowercase()]).unwrap();
        }
    }
    tx.commit().unwrap();
    let reader = Library::open_read_only(profile.path()).unwrap().unwrap();
    let mut cache = PickerCache::default();
    let scope = &reader.sources().unwrap()[0];
    compare(&mut cache, &reader, "hsg", Some(scope));
    compare(&mut cache, &reader, "api:get", None);
    assert!(cache.index.is_none());
    for query in [
        "a",
        "az",
        "azz",
        "az",
        "a",
        "0",
        "01",
        "h",
        "hs",
        "hsg",
        "HTTPServer::get",
        "get",
        "GET",
        "shared:get",
        "i",
        "ité",
        "İt",
        "ος",
        "σ",
        "key",
        "É",
        "::",
        " ",
        "missing",
    ] {
        compare(&mut cache, &reader, query, None);
    }
    assert!(cache.index.is_some());
    compare(&mut cache, &reader, "get", Some(scope));
    // Replace a pack between lookups, reusing the source key and version.
    writer.db.execute_batch("DELETE FROM symbols WHERE source_key=2;
        UPDATE sources SET folder='pack-new' WHERE key=2;
        INSERT INTO symbols(source_key,name,folded,kind,page) VALUES (2,'MissingNow','missingnow','Type','api.html');").unwrap();
    compare(&mut cache, &reader, "missingn", None);
    compare(&mut cache, &reader, "get", None);
    // Same state as a pack set that exceeded the cache budget.
    cache.index = None;
    compare(&mut cache, &reader, "get", None);
    assert!(cache.index.is_none());
}
