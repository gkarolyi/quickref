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
    cache.warm(&reader).unwrap();
    // A queued second warm-up must reuse the first index and its candidates.
    assert_eq!(cache.index.as_ref().unwrap().previous, "missing");
    compare(&mut cache, &reader, "get", Some(scope));
    // Replace a pack between lookups, reusing the source key and version.
    writer.db.execute_batch("DELETE FROM symbols WHERE source_key=2;
        UPDATE sources SET folder='pack-new' WHERE key=2;
        INSERT INTO symbols(source_key,name,folded,kind,page) VALUES (2,'MissingNow','missingnow','Type','api.html');").unwrap();
    assert!(
        cache
            .search_if_ready(&reader, "missingn", None)
            .unwrap()
            .is_none()
    );
    cache.warm(&reader).unwrap();
    compare(&mut cache, &reader, "missingn", None);
    compare(&mut cache, &reader, "get", None);
    // Same state as a pack set that exceeded the cache budget.
    cache.index = None;
    compare(&mut cache, &reader, "get", None);
    assert!(cache.index.is_none());
}

#[test]
fn change_during_warmup_discards_the_old_snapshot() {
    let profile = tempfile::tempdir().unwrap();
    let writer = Library::open(profile.path()).unwrap();
    writer.db.execute_batch("PRAGMA journal_mode=WAL;
        INSERT INTO sources VALUES (1,'api','API','1','test','pack-old');
        INSERT INTO symbols(source_key,name,folded,kind,page) VALUES (1,'Old','old','Type','api.html');").unwrap();
    let reader = Library::open_read_only(profile.path()).unwrap().unwrap();
    // Commit a replacement from a second connection exactly when the first
    // snapshot's symbol is read, without sleeps or a timing-dependent race.
    reader
        .db
        .create_scalar_function(
            "replace_pack",
            1,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            move |ctx| {
                let name: String = ctx.get(0)?;
                if name == "Old" {
                    writer.db.execute_batch(
                        "BEGIN;
                UPDATE sources SET folder='pack-new';
                UPDATE symbols SET name='New',folded='new';
                COMMIT;",
                    )?;
                }
                Ok(name)
            },
        )
        .unwrap();
    reader
        .db
        .execute_batch(
            "CREATE TEMP VIEW symbols AS
        SELECT id,source_key,replace_pack(name) AS name FROM main.symbols",
        )
        .unwrap();
    let mut cache = PickerCache::default();
    cache.warm(&reader).unwrap();
    let fresh = Library::open_read_only(profile.path()).unwrap().unwrap();
    let hits = cache.search_if_ready(&fresh, "new", None).unwrap().unwrap();
    assert_eq!(hits[0].hit.name, "New");
}

#[test]
fn ancestor_matches_fill_remaining_slots_once_in_cached_and_scoped_search() {
    let profile = tempfile::tempdir().unwrap();
    let writer = Library::open(profile.path()).unwrap();
    writer
        .db
        .execute_batch(
            "INSERT INTO sources VALUES (1,'book','Book','1','test','pack');
         INSERT INTO symbols(id,source_key,name,folded,kind,page) VALUES
         (1,1,'Geometry Vectors','geometry vectors','Page','direct.html'),
         (2,1,'Vectors','vectors','Page','child.html'),
         (3,1,'Vectors','vectors','Page','sibling.html');
         INSERT INTO navigation(source_key,position,id,parent,title,symbol_id) VALUES
         (1,0,'root',NULL,'Geometry',NULL),
         (1,1,'direct','root','Direct',1),
         (1,2,'child','root','Child',2),
         (1,3,'alias','root','Alias',2),
         (1,4,'sibling',NULL,'Other chapter',3);",
        )
        .unwrap();
    let reader = Library::open_read_only(profile.path()).unwrap().unwrap();
    let mut cache = PickerCache::default();
    let query = "Geometry vec";
    for edit in ["Geometry", "Geometry v", query] {
        compare(&mut cache, &reader, edit, None);
    }
    let hits = cache
        .search_if_ready(&reader, query, None)
        .unwrap()
        .unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].hit.id, "installed-1");
    assert_eq!(hits[1].hit.id, "installed-2");
    assert_eq!(hits[1].ranges, [0..3]);
    assert_eq!(reader.search("book:Geometry vec", None).unwrap().len(), 2);
    assert_eq!(reader.search_version(query, "book", "1").unwrap().len(), 2);
    assert!(
        reader
            .search_version(query, "book", "2")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        reader
            .search_picker("book:Geometry vec", None)
            .unwrap()
            .len(),
        2
    );
    assert!(
        reader
            .search_picker_in(query, Some(("other,book", None)))
            .unwrap()
            .is_empty()
    );
}
