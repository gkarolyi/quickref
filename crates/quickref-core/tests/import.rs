#![allow(unused_crate_dependencies)]

use base64::{Engine, engine::general_purpose::STANDARD};
use quickref_core::{Document, Library, build_pack, validate_pack};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn page(document: &Document) -> (String, &str) {
    let (body, fragment) = document
        .url
        .strip_prefix("data:text/html;base64,")
        .unwrap()
        .split_once('#')
        .unwrap();
    (
        String::from_utf8(STANDARD.decode(body).unwrap()).unwrap(),
        fragment,
    )
}

#[test]
fn builds_installs_and_reads_both_formats_after_reopening() {
    let temp = tempfile::tempdir().unwrap();
    let generated = temp.path().join("built.quickref");
    let root = temp.path().join("app");
    assert_eq!(
        build_pack(&fixture("orbit.quickref"), &generated)
            .unwrap()
            .version,
        "1.2.0"
    );
    assert_eq!(validate_pack(&generated).unwrap().id, "orbit");
    assert_eq!(
        fs::read(generated.join("symbols.json")).unwrap(),
        fs::read(fixture("orbit.quickref/symbols.json")).unwrap()
    );
    {
        let mut library = Library::open(&root).unwrap();
        assert_eq!(library.import(&generated).unwrap().name, "Orbit Toolkit");
        assert_eq!(
            library.import(&fixture("Survey.docset")).unwrap().version,
            "2.4"
        );
        assert!(
            library
                .import(&generated)
                .unwrap_err()
                .to_string()
                .contains("already installed")
        );
        assert_eq!(fs::read_dir(root.join("content")).unwrap().count(), 2);
    }
    fs::remove_dir_all(&generated).unwrap();
    let library = Library::open(&root).unwrap();
    assert_eq!(library.sources().unwrap().len(), 2);
    let hits = library.search("  ROTATE  ", None).unwrap();
    assert_eq!(
        hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(),
        [
            "rotate",
            "rotate",
            "rotateAxis",
            "reorganizeTiltAngleToEast"
        ]
    );
    let orbit = library.search("oRbIt:rotate", Some("survey")).unwrap();
    assert_eq!(orbit.len(), 3);
    assert_eq!(orbit[0].version, "1.2.0");
    assert_eq!(
        library.search("Orbit Toolkit:rotateAxis", None).unwrap()[0].name,
        "rotateAxis"
    );
    assert_eq!(
        library.search("Orbit::Frame", None).unwrap()[0].name,
        "Orbit::Frame"
    );
    assert_eq!(library.search("rotate", Some("survey")).unwrap().len(), 1);
    assert!(
        library
            .search("survey:rotateAxis", None)
            .unwrap()
            .is_empty()
    );

    let doc = library.document(&orbit[0].id).unwrap();
    let (html, fragment) = page(&doc);
    assert_eq!(fragment, "rotate%28angle%29");
    assert!(html.contains("id=\"rotate(angle)\""));
    assert!(html.contains("src=\"data:image/png;base64,"));
    assert_eq!(doc.outline.len(), 3);
    assert!(doc.attribution.contains("CC0"));
    let next = library.document(&orbit[1].id).unwrap();
    assert_eq!(page(&next), (html, "rotate%2Daxis"));

    let survey = library.search("survey:rotate", None).unwrap();
    let doc = library.document(&survey[0].id).unwrap();
    let (html, fragment) = page(&doc);
    assert_eq!(fragment, "%2F%2Fapple%5Fref%2Ffunc%2Frotate");
    assert!(html.contains("name=\"//apple_ref/func/rotate\""));
    for forbidden in [
        "<script",
        "javascript:",
        "<base",
        "<link",
        "http-equiv=\"refresh",
        "<iframe",
        "<svg",
        "<form",
        "onload=",
        "127.0.0.1",
        "srcset=",
        "packScript",
        "<input",
    ] {
        assert!(!html.contains(forbidden), "Unexpected output: {forbidden}");
    }
    assert!(html.contains("default-src 'none'"));
}

#[test]
fn rejects_malformed_targets_versions_and_missing_files_without_indexing() {
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("bad.quickref");
    build_pack(&fixture("orbit.quickref"), &pack).unwrap();
    let mut library = Library::open(&temp.path().join("app")).unwrap();
    for (target, reason) in [
        ("../outside.html", "unsafe"),
        ("api/%2e%2e/frame.html", "unsafe"),
        ("/absolute.html", "unsafe"),
        ("https://example.org/page.html", "unsafe"),
        ("C:%5Coutside.html", "unsafe"),
        ("\\\\host\\file.html", "unsafe"),
        ("api/frame.html:stream", "unsafe"),
        ("api/COM1.html", "unsafe"),
        ("api/frame.html#%00", "invalid fragment"),
        ("api/gone.html#heading", "gone.html"),
    ] {
        fs::write(
            pack.join("symbols.json"),
            serde_json::to_vec(&[
                serde_json::json!({"name":"Bad","kind":"Function","target":target}),
            ])
            .unwrap(),
        )
        .unwrap();
        let err = library.import(&pack).unwrap_err().to_string();
        assert!(err.contains(reason), "{target:?}: {err}");
        assert!(library.sources().unwrap().is_empty());
    }
    let path = pack.join("manifest.json");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("\"format_version\": 1", "\"format_version\": 2"),
    )
    .unwrap();
    assert!(
        library
            .import(&pack)
            .unwrap_err()
            .to_string()
            .contains("Unsupported QuickRef pack format version 2")
    );
}

#[test]
fn rejects_unknown_indexes_and_views_without_legacy_tables() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Legacy.docset/Contents/Resources");
    fs::create_dir_all(path.join("Documents")).unwrap();
    fs::copy(
        fixture("Survey.docset/Contents/Info.plist"),
        path.join("../Info.plist"),
    )
    .unwrap();
    let db = rusqlite::Connection::open(path.join("docSet.dsidx")).unwrap();
    for schema in [
        "CREATE TABLE other(name,type,path)",
        "CREATE VIEW searchIndex AS SELECT * FROM other",
    ] {
        db.execute_batch(schema).unwrap();
        assert!(
            validate_pack(&temp.path().join("Legacy.docset"))
                .unwrap_err()
                .to_string()
                .contains("standard searchIndex")
        );
    }
}

fn legacy_fixture(root: &Path) -> (PathBuf, rusqlite::Connection) {
    let bundle = root.join("Compass.docset");
    let resources = bundle.join("Contents/Resources");
    fs::create_dir_all(resources.join("Documents")).unwrap();
    for file in [
        "Contents/Info.plist",
        "Contents/Resources/Documents/compass guide.html",
    ] {
        fs::copy(fixture("legacy-dash").join(file), bundle.join(file)).unwrap();
    }
    let db = rusqlite::Connection::open(resources.join("docSet.dsidx")).unwrap();
    db.execute_batch(include_str!(
        "../../../fixtures/legacy-dash/Contents/Resources/index.sql"
    ))
    .unwrap();
    (bundle, db)
}

#[test]
fn installs_legacy_dash_symbols_and_resolves_separate_anchors() {
    let temp = tempfile::tempdir().unwrap();
    let (bundle, db) = legacy_fixture(temp.path());
    assert_eq!(validate_pack(&bundle).unwrap().id, "compass");
    // A leftover view from another reader is ignored, not executed.
    db.execute_batch("CREATE VIEW searchIndex AS SELECT name FROM missing_table")
        .unwrap();
    drop(db);
    let root = temp.path().join("app");
    assert_eq!(
        Library::open(&root)
            .unwrap()
            .import(&bundle)
            .unwrap()
            .version,
        "1.0"
    );
    fs::remove_dir_all(bundle).unwrap();
    let library = Library::open(&root).unwrap();
    for (name, expected, marker) in [
        (
            "trueNorth",
            "%2F%2Fapple%5Fref%2Ffunc%2FtrueNorth",
            "name=\"//apple_ref/func/trueNorth\"",
        ),
        (
            "magneticOffset",
            "magnetic%28offset%29",
            "id=\"magnetic(offset)\"",
        ),
        (
            "adjustMagneticOffset",
            "magnetic%28offset%29",
            "id=\"magnetic(offset)\"",
        ),
        ("calibrateCompass", "calibration", "id=\"calibration\""),
    ] {
        let results = library.search(&format!("compass:{name}"), None).unwrap();
        assert_eq!(results[0].name, name);
        let document = library.document(&results[0].id).unwrap();
        let (html, fragment) = page(&document);
        assert_eq!(fragment, expected);
        assert!(html.contains(marker));
        assert_eq!(document.outline.len(), 5);
    }
    let guide = library
        .search("Compass Reference", Some("compass"))
        .unwrap();
    assert_eq!(guide[0].kind, "Guide");
    assert!(!library.document(&guide[0].id).unwrap().url.contains('#'));
}

#[test]
fn rejects_unsafe_or_broken_legacy_dash_indexes_without_installing() {
    let temp = tempfile::tempdir().unwrap();
    let mut library = Library::open(&temp.path().join("app")).unwrap();
    for (sql, expected) in [
        (
            "UPDATE ZFILEPATH SET ZPATH = '%2e%2e/outside.html' WHERE Z_PK = 1",
            "unsafe relative page path",
        ),
        (
            "UPDATE ZTOKENMETAINFORMATION SET ZANCHOR = '%00' WHERE Z_PK = 1",
            "invalid fragment",
        ),
        (
            "UPDATE ZTOKEN SET ZMETAINFORMATION = 99 WHERE Z_PK = 1",
            "Null",
        ),
        (
            "ALTER TABLE ZFILEPATH RENAME TO backup; CREATE VIEW ZFILEPATH AS SELECT * FROM backup",
            "four legacy ZDash tables",
        ),
    ] {
        let variant = tempfile::tempdir().unwrap();
        let (bundle, db) = legacy_fixture(variant.path());
        db.execute_batch(sql).unwrap();
        drop(db);
        let error = library.import(&bundle).unwrap_err().to_string();
        assert!(error.contains(expected), "{sql}: {error}");
        assert!(library.sources().unwrap().is_empty());
    }
}

#[cfg(unix)]
#[test]
fn rejects_file_and_directory_symlinks_including_unindexed_assets() {
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("links.quickref");
    build_pack(&fixture("orbit.quickref"), &pack).unwrap();
    let external = temp.path().join("outside.html");
    fs::write(&external, "outside").unwrap();
    let bad = pack.join("pages/extra");
    std::os::unix::fs::symlink(&external, &bad).unwrap();
    assert!(
        validate_pack(&pack)
            .unwrap_err()
            .to_string()
            .contains("Links")
    );
    fs::remove_file(&bad).unwrap();
    let target = pack.join("pages/api/frame.html");
    fs::remove_file(&target).unwrap();
    std::os::unix::fs::symlink(external, target).unwrap();
    assert!(
        validate_pack(&pack)
            .unwrap_err()
            .to_string()
            .contains("not accepted")
    );
    fs::rename(pack.join("pages/api"), temp.path().join("api")).unwrap();
    std::os::unix::fs::symlink(temp.path().join("api"), pack.join("pages/api")).unwrap();
    assert!(
        validate_pack(&pack)
            .unwrap_err()
            .to_string()
            .contains("Not a real directory")
    );
}
