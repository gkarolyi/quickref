use quickref_core::{DocumentLink, Library, build_pack, validate_pack};
use rusqlite::Connection;
use serde_json::json;
use std::{fs, path::Path};

fn source(dir: &Path, version: &str) {
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("manifest.json"), json!({
        "format_version":1, "id":"math", "name":"Mathematics", "version":version,"attribution":"Example"
    }).to_string()).unwrap();
    fs::write(
        dir.join("pages/graphs + trees.html"),
        "<h1 id='paths'>Paths</h1><script id='script'></script>",
    )
    .unwrap();
    fs::write(dir.join("pages/index.xhtml"), "<a name='I'>Foundations</a>").unwrap();
    let target = "graphs%20%2B%20trees.html#paths";
    fs::write(
        dir.join("symbols.tsv"),
        format!("Paths\tSection\t{target}\nAlias\tSection\t{target}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("symbols.json"),
        json!([
            {"name":"Paths", "kind":"Section", "target":target},
            {"name":"Alias", "kind":"Section", "target":target}
        ])
        .to_string(),
    )
    .unwrap();
}

#[test]
fn builds_and_installs_ordered_version_local_navigation() {
    let home = tempfile::tempdir().unwrap();
    let input = home.path().join("input");
    let pack = home.path().join("math.quickref");
    source(&input, "1");
    let tree = json!([
        {"id":"paths", "parent":"graphs", "title":"Paths", "target":"graphs%20+%20trees.html#%70aths"},
        {"id":"part", "title":"Foundations"},
        {"id":"end", "title":"Appendix", "target":"index.xhtml#I"},
        {"id":"graphs", "parent":"part", "title":"Graphs", "target":"graphs%20+%20trees.html"},
        {"id":"again", "parent":"part", "title":"Paths", "target":"graphs%20%2B%20trees.html#paths"}
    ]).to_string();
    fs::write(input.join("navigation.json"), &tree).unwrap();
    fs::write(
        input.join("pages/quickref-book.html"),
        "<h1><a href='index.xhtml'>Legacy</a></h1>",
    )
    .unwrap();
    build_pack(&input, &pack).unwrap();
    assert_eq!(
        fs::read_to_string(pack.join("navigation.json")).unwrap(),
        tree
    );
    validate_pack(&pack).unwrap();
    let mut db = Library::open(home.path()).unwrap();
    db.import(&pack).unwrap();
    source(&input, "2");
    db.import(&input).unwrap();
    fs::remove_dir_all(pack).unwrap();
    fs::remove_dir_all(input).unwrap();
    drop(db);

    let mut db = Library::open(home.path()).unwrap();
    let first = db.navigation("math", "1").unwrap();
    let second = db.navigation("math", "2").unwrap();
    assert_eq!(
        first.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
        ["part", "graphs", "paths", "again", "end"]
    );
    assert_eq!(first[0].target, None);
    assert_eq!(first[1].symbol_id, None);
    assert_eq!(first[2].parent.as_deref(), Some("graphs"));
    assert_eq!(first[2].symbol_id, first[3].symbol_id);
    assert_ne!(first[2].symbol_id, second[2].symbol_id);
    let hit = db.symbol(first[2].symbol_id.unwrap()).unwrap().unwrap();
    assert_eq!(hit.name, "Paths");
    assert_eq!(hit.version, "1");
    let Some(DocumentLink::Offline(local)) =
        DocumentLink::parse("index.html", first[4].target.as_deref().unwrap())
    else {
        panic!()
    };
    let doc = db.document(&hit.id, Some(local)).unwrap();
    assert_eq!(doc.path, "index.xhtml");
    assert_eq!(doc.fragment.as_deref(), Some("I"));
    assert!(doc.linked_symbol.is_none());
    db.remove_version("math", "1").unwrap();
    assert!(db.navigation("math", "1").unwrap().is_empty());
    assert_eq!(db.navigation("math", "2").unwrap(), second);
    let sql = Connection::open(home.path().join("library.sqlite3")).unwrap();
    assert_eq!(
        sql.query_row("SELECT count(*) FROM navigation", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        5
    );
}

#[test]
fn rejects_invalid_graphs_and_targets_before_publishing() {
    let home = tempfile::tempdir().unwrap();
    let input = home.path().join("input");
    source(&input, "1");
    let mut db = Library::open(home.path()).unwrap();
    let file = input.join("navigation.json");
    let deep = (0..65)
        .map(|i: u32| {
            let parent = i.checked_sub(1).map(|n| n.to_string());
            json!({"id":i.to_string(), "title":"A", "parent": parent})
        })
        .collect::<Vec<_>>();
    for bad in [
        json!([]),
        json!(deep),
        json!([{"id":"a","title":"A"},{"id":"a","title":"B"}]),
        json!([{"id":"a","title":"A","parent":"b"}]),
        json!([{"id":"a","title":"A","parent":"a"}]),
        json!([{"id":"a","title":"A","parent":"b"},{"id":"b","title":"B","parent":"a"}]),
        json!([{"id":" ","title":"A"}]),
        json!([{"id":"a","title":"Bad\nlabel"}]),
        json!([{"id":"a","title":"A","symbol_id":1}]),
    ] {
        fs::write(&file, bad.to_string()).unwrap();
        assert!(db.import(&input).is_err(), "{bad}");
    }
    for target in [
        "https://example.org/index.xhtml",
        "//external/index.xhtml",
        "/index.xhtml",
        "../index.xhtml",
        "sub/%2e%2e/index.xhtml",
        "index.xhtml?unsafe",
        "index.xhtml#%00",
        "index.xhtml#i",
        "graphs%20+%20trees.html#script",
        "missing.html",
        "index.txt",
    ] {
        fs::write(
            &file,
            json!([{"id":"a","title":"A","target":target}]).to_string(),
        )
        .unwrap();
        assert!(db.import(&input).is_err(), "{target}");
        assert!(validate_pack(&input).is_err(), "{target}");
    }
    let output = home.path().join("output");
    assert!(build_pack(&input, &output).is_err());
    assert!(!output.exists());
    assert!(db.sources().unwrap().is_empty());
    assert_eq!(
        fs::read_dir(home.path().join("content")).unwrap().count(),
        0
    );
}

#[test]
fn legacy_headings_work_before_and_after_writable_migration() {
    let home = tempfile::tempdir().unwrap();
    let input = home.path().join("input");
    source(&input, "1");
    let mut db = Library::open(home.path()).unwrap();
    db.import(&input).unwrap();
    assert!(db.navigation("math", "1").unwrap().is_empty());
    source(&input, "2");
    fs::write(
        input.join("pages/quickref-book.html"),
        "
        <h1><a href='./index.xhtml'>I. Foundations</a></h1>
        <h3><a href='graphs%20+%20trees.html#%70aths'>1. <b>Paths</b></a></h3>
        <h2><a href='../unsafe.html'>Unsafe</a></h2>
        <h2><a href='missing.html'>Broken</a></h2>
        <h1><a href='https://example.org'>External</a></h1>",
    )
    .unwrap();
    db.import(&input).unwrap();
    let expected = db.navigation("math", "2").unwrap();
    assert_eq!(expected.len(), 2);
    assert_eq!(expected[1].title, "1. Paths");
    assert_eq!(expected[1].parent.as_ref(), Some(&expected[0].id));
    assert!(expected[1].symbol_id.is_some());
    drop(db);
    let sql = Connection::open(home.path().join("library.sqlite3")).unwrap();
    sql.execute("DROP TABLE navigation", []).unwrap();
    let reader = Library::open_read_only(home.path()).unwrap().unwrap();
    assert_eq!(reader.navigation("math", "2").unwrap(), expected);
    assert!(!sql.table_exists(None, "navigation").unwrap());
    let db = Library::open(home.path()).unwrap();
    let count: i64 = sql
        .query_row("SELECT count(*) FROM navigation", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(reader.navigation("math", "2").unwrap(), expected);
    assert!(db.navigation("math", "1").unwrap().is_empty());
    assert_eq!(db.navigation("math", "2").unwrap(), expected);
}
