use quickref_core::Library;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_quickref-cli"));
    cmd.env("QUICKREF_HOME", root)
        .env("QUICKREF_GPUI_HOME", root.join("unused"));
    cmd
}

fn success(cmd: &mut Command) -> String {
    let output = cmd.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn json(root: &Path, args: &[&str]) -> Value {
    let out = success(cli(root).args(args).arg("--json"));
    serde_json::from_str(&out).unwrap()
}

fn error(root: &Path, args: &[&str]) -> String {
    let output = cli(root).args(args).output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

#[test]
fn list_search_and_show_share_the_desktop_profile_without_recording_history() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut db = Library::open(root).unwrap();
    let orbit = db
        .import(&Path::new(FIXTURES).join("orbit.quickref"))
        .unwrap();
    db.import(&Path::new(FIXTURES).join("rust.quickref"))
        .unwrap();
    let list = json(root, &["list"]);
    assert_eq!(list[0], json!(orbit));
    assert_eq!(list[1]["id"], "rust-collections");
    let legacy = success(
        cli(root)
            .env_remove("QUICKREF_HOME")
            .env("QUICKREF_GPUI_HOME", root)
            .args(["--json", "list"]),
    );
    assert_eq!(serde_json::from_str::<Value>(&legacy).unwrap(), list);
    assert!(success(cli(root).arg("list")).contains("Orbit Toolkit"));

    let hits = json(
        root,
        &[
            "search",
            "rotate",
            "--source",
            "orbit",
            "--version",
            "1.2.0",
            "--limit",
            "1",
        ],
    );
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["name"], "rotate");
    let id = hits[0]["id"].as_str().unwrap();
    assert!(success(cli(root).args(["search", "orbit:rotate"])).contains(id));
    assert_eq!(
        json(root, &["search", "rotate", "--source", "orbit"])[0],
        hits[0]
    );
    assert_eq!(
        json(
            root,
            &["search", "rotate", "--source", "orbit", "--version", "0"]
        ),
        json!([])
    );
    assert_eq!(
        json(
            root,
            &["search", "orbit:rotate", "--source", "rust-collections"]
        ),
        json!([])
    );
    let doc = json(root, &["show", id]);
    assert_eq!(doc["id"], id);
    assert_eq!(doc["source"], orbit.name);
    assert_eq!(doc["fragment"], "rotate(angle)");
    assert_eq!(doc["path"], "api/rotation guide.html");
    assert_eq!(doc["attribution"], orbit.attribution);
    let text = doc["text"].as_str().unwrap();
    assert!(text.contains("let east = Vec2(1, 0)\nlet north = rotate(east, π / 2)"));
    assert!(!text.contains("<pre>") && !text.contains("base64"));
    let human = success(cli(root).args(["show", id]));
    assert!(human.contains("#rotate(angle)") && human.contains(text));
    assert!(db.last_page().unwrap().is_none());
    assert!(db.picker_recents(None).unwrap().is_empty());
    assert!(!root.join("unused").exists());
}

#[test]
fn search_and_show_identify_sources_with_the_same_name_and_version() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let mut db = Library::open(root).unwrap();
    let pack = root.join("sample.quickref");
    fs::create_dir_all(pack.join("pages")).unwrap();
    fs::write(
        pack.join("symbols.json"),
        r#"[{"name":"run","kind":"Function","target":"index.html"}]"#,
    )
    .unwrap();
    for id in ["first", "second"] {
        let manifest = json!({"format_version":1,"id":id,"name":"Sample","version":"1","attribution":"Example"});
        fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
        fs::write(pack.join("pages/index.html"), format!("<p>{id}</p>")).unwrap();
        db.import(&pack).unwrap();
    }
    let hits = json(root, &["search", "run"]);
    assert_eq!(hits.as_array().unwrap().len(), 2);
    for source_id in ["first", "second"] {
        let scoped = json(root, &["search", "run", "--source", source_id]);
        let hit = &scoped[0];
        assert!(hits.as_array().unwrap().contains(hit));
        assert_eq!(hit["source"], "Sample");
        assert_eq!(hit["source_id"], source_id);
        let doc = json(root, &["show", hit["id"].as_str().unwrap()]);
        assert_eq!(doc["source_id"], source_id);
        assert_eq!(doc["text"], source_id);
    }
}

#[test]
fn show_rejects_removed_ids_even_after_installing_a_different_source() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let mut db = Library::open(root).unwrap();
    let orbit = db
        .import(&Path::new(FIXTURES).join("orbit.quickref"))
        .unwrap();
    let hits = json(root, &["search", "rotate"]);
    let id = hits[0]["id"].as_str().unwrap();
    db.remove_version(&orbit.id, &orbit.version).unwrap();
    db.import(&Path::new(FIXTURES).join("rust.quickref"))
        .unwrap();
    assert!(error(root, &["show", id, "--json"]).contains("not found"));
    assert!(error(root, &["show", "../map.html"]).contains("Invalid"));
}

#[test]
fn help_skill_and_offline_lookups_do_not_create_a_profile() {
    let temp = tempfile::tempdir().unwrap();
    let root = &temp.path().join("absent");
    assert!(success(cli(root).arg("--help")).contains("QUICKREF_HOME"));
    for name in ["list", "search", "show", "discover", "install", "skill"] {
        let help = success(cli(root).args(["help", name]));
        assert!(
            help.contains("Examples") && help.contains("--json"),
            "{help}"
        );
        assert_eq!(help, success(cli(root).args([name, "--help"])));
    }
    let skill = success(cli(root).arg("skill"));
    assert!(skill.starts_with(include_str!("../SKILL.md")));
    assert!(skill.contains(&success(cli(root).arg("--help"))));
    assert_eq!(json(root, &["skill"]), skill);
    assert_eq!(json(root, &["list"]), json!([]));
    assert_eq!(json(root, &["search", "rotate"]), json!([]));
    assert!(success(cli(root).arg("list")).contains("No installed docsets"));
    error(root, &["show", "installed-1"]);
    error(root, &["search", "rotate", "--limit", "0"]);
    error(root, &["search", "rotate", "--limit", "41"]);
    error(root, &["search", "rotate", "--version", "2"]);
    error(root, &["install", "invalid", "rust"]);
    error(root, &["install", "devdocs", "rust", "--version", "2"]);
    assert!(!root.exists());
}

#[test]
fn discover_and_install_use_exact_ids_from_the_shared_catalog_cache() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let cache = root.join("cache");
    fs::create_dir(&cache).unwrap();
    fs::write(
        cache.join("devdocs-catalog.json"),
        r#"[{"name":"Ruby","slug":"ruby~4.0","release":"4.0.1","db_size":123}]"#,
    )
    .unwrap();
    fs::write(
        cache.join("dash-manifest.json"),
        r#"{"Ruby":{"title":"Ruby"}}"#,
    )
    .unwrap();
    fs::write(
        cache.join("dash-catalog.json"),
        r#"[{"name":"Ruby","title":"Ruby","versions":[null,"3.2"],"icon":"ignored"}]"#,
    )
    .unwrap();
    let results = json(root, &["discover", "rUb"]);
    assert_eq!(
        results,
        json!([
            {"provider":"dash", "id":"Ruby", "name":"Ruby", "version":"3.2", "size":0},
            {"provider":"devdocs", "id":"ruby~4.0", "name":"Ruby", "version":"4.0.1", "size":123}
        ])
    );
    assert_eq!(
        json(root, &["discover", "--provider", "dash"]),
        json!([results[0]])
    );
    assert!(success(cli(root).args(["discover", "4.0"])).contains("ruby~4.0"));
    assert_eq!(json(root, &["discover", "no-such-docset"]), json!([]));
    assert!(error(root, &["install", "devdocs", "Ruby", "--json"]).contains("does not publish"));
    assert!(error(root, &["install", "dash", "ruby"]).contains("Unknown Dash docset"));
    assert_eq!(json(root, &["list"]), json!([]));
    fs::write(cache.join("dash-catalog.json"), "{").unwrap();
    assert!(error(root, &["discover", "--json"]).contains("dash catalog"));
    assert_eq!(
        json(root, &["discover", "--provider", "devdocs"]),
        json!([results[1]])
    );
}
