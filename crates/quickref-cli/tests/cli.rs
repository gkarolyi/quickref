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

#[cfg(target_os = "linux")]
#[test]
fn interactive_lookups_style_only_human_output() {
    use rustix::pty::{self, OpenptFlags};
    use std::io::Read;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    Library::open(root)
        .unwrap()
        .import(&Path::new(FIXTURES).join("rust.quickref"))
        .unwrap();
    let tty = |args: &[&str], term: &str, no_color: &str| {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let master = pty::openpt(flags).unwrap();
        pty::unlockpt(&master).unwrap();
        let slave = pty::ioctl_tiocgptpeer(&master, flags).unwrap();
        let mut child = cli(root)
            .args(args)
            .env("TERM", term)
            .env("NO_COLOR", no_color)
            .env("PAGER", "")
            .stdout(slave)
            .spawn()
            .unwrap();
        let mut bytes = vec![];
        // Linux returns EIO after the last slave descriptor is closed.
        if let Err(e) = fs::File::from(master).read_to_end(&mut bytes) {
            assert_eq!(e.raw_os_error(), Some(rustix::io::Errno::IO.raw_os_error()));
        }
        assert!(child.wait().unwrap().success());
        String::from_utf8(bytes).unwrap().replace("\r\n", "\n")
    };
    let target = "rust-collections:Entry::or_insert_with";
    for args in [&["list"][..], &["search", "Entry"], &["show", target]] {
        let piped = success(cli(root).args(args));
        assert!(!piped.contains('\x1b'));
        let styled = tty(args, "xterm", "");
        assert!(styled.contains("\x1b[1;36m"));
        assert_eq!(tty(args, "dumb", ""), piped);
        assert_eq!(tty(args, "xterm", "1"), piped);
        assert_eq!(tty(&[args, &["--plain"]].concat(), "xterm", ""), piped);
        let json_args = [args, &["--json"]].concat();
        assert_eq!(
            tty(&json_args, "xterm", ""),
            success(cli(root).args(&json_args))
        );
    }
    for args in [
        vec!["show", target, "--markdown"],
        vec!["show", target, "--markdown", "--json"],
    ] {
        assert_eq!(tty(&args, "xterm", ""), success(cli(root).args(&args)));
    }
}

#[test]
fn markdown_show_keeps_the_json_contract_and_mixed_languages() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    Library::open(root)
        .unwrap()
        .import(&Path::new(FIXTURES).join("rust.quickref"))
        .unwrap();
    let target = "rust-collections:Entry::or_insert_with";
    let plain = json(root, &["show", target]);
    let mut rich = json(root, &["show", target, "--markdown"]);
    let body = rich.as_object_mut().unwrap().remove("markdown").unwrap();
    assert_eq!(plain, rich);
    let md = body.as_str().unwrap();
    assert_eq!(
        success(cli(root).args(["show", target, "--markdown"])),
        format!("{md}\n")
    );
    assert!(md.contains("```rust\npub fn or_insert_with<F: FnOnce() -> V>(\n    self,"));
    assert!(!md.contains("Entry::and") && !md.contains("map.html#entry"));
    assert!(
        !plain["text"]
            .as_str()
            .unwrap()
            .contains("Entry::and_modify")
    );
    let entry = success(cli(root).args(["show", "rust-collections:Entry", "--markdown"]));
    assert!(entry.contains("```bash\n") && entry.contains("[HashMap::entry](map.html#entry)"));
    let page = success(cli(root).args(["show", "rust-collections:HashMap", "--markdown"]));
    assert!(page.starts_with("## HashMap\n") && page.contains("## HashMap::new"));
    assert!(page.contains("`Eq` and `Hash`"));
    assert!(page.contains("* Read a value with [get](#get)."));
    assert!(page.contains("| Method") && page.contains("| Missing key"));
    assert!(page.contains("\n| ---") && page.contains("| Update in place |"));
}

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
    assert_eq!(json(root, &["toc", "orbit"]), json!([]));
    assert!(success(cli(root).args(["toc", "orbit"])).contains("No table of contents"));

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
    assert!(id.starts_with("installed-"));
    assert_eq!(hits[0]["reference"], "orbit@1.2.0:rotate");
    let human = success(cli(root).args(["search", "orbit:rotate"]));
    assert!(human.contains(id) && human.contains("orbit@1.2.0:rotate"));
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
    assert_eq!(doc["reference"], hits[0]["reference"]);
    assert_eq!(doc, json(root, &["show", "orbit:rotate"]));
    assert_eq!(doc, json(root, &["show", "orbit@1.2.0:rotate"]));
    let entry = json(root, &["show", "rust-collections:HashMap::entry"]);
    assert_eq!(entry["fragment"], "entry");
    let section = entry["text"].as_str().unwrap();
    assert!(
        section.starts_with("HashMap::entry") && section.contains("Choosing an update strategy")
    );
    assert!(!section.contains("pub fn get<"));
    for reference in [
        "rust:HashMap::entry",
        "orbit:Rotate",
        "orbit:rot",
        "orbit@0:rotate",
    ] {
        assert!(error(root, &["show", reference]).contains("not found"));
    }
    for malformed in [":rotate", "orbit:", "orbit@:rotate"] {
        assert!(error(root, &["show", malformed]).contains("Invalid"));
    }
    assert_eq!(doc["source"], orbit.name);
    assert_eq!(doc["fragment"], "rotate(angle)");
    assert_eq!(doc["path"], "api/rotation guide.html");
    assert_eq!(doc["attribution"], orbit.attribution);
    let text = doc["text"].as_str().unwrap();
    assert!(text.contains("let east = Vec2(1, 0)\nlet north = rotate(east, π / 2)"));
    assert!(!text.contains("<pre>") && !text.contains("base64"));
    assert!(!text.contains("rotateAxis"));
    let human = success(cli(root).args(["show", id]));
    assert!(human.contains("#rotate(angle)") && human.contains(text));
    assert!(db.last_page().unwrap().is_none());
    assert!(db.picker_recents(None).unwrap().is_empty());
    assert!(!root.join("unused").exists());
}

#[test]
fn toc_preserves_reading_order_and_links_to_versioned_search_and_show() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let mut db = Library::open(root).unwrap();
    let pack = root.join("book.quickref");
    fs::create_dir_all(pack.join("pages")).unwrap();
    fs::write(
        pack.join("pages/index.html"),
        "<h2 id='vectors'>Vectors</h2>",
    )
    .unwrap();
    let symbols = json!([
        {"name":"Vectors","kind":"Section","target":"index.html#vectors"},
        {"name":"Appendix","kind":"Page","target":"index.html"}
    ]);
    let navigation = json!([
        {"id":"start","title":"Geometry"},
        {"id":"chapter","parent":"start","title":"Basics"},
        {"id":"vectors","parent":"chapter","title":"Vectors","target":"index.html#vectors"},
        {"id":"appendix","title":"Appendix","target":"index.html"}
    ]);
    fs::write(pack.join("symbols.json"), symbols.to_string()).unwrap();
    fs::write(pack.join("navigation.json"), navigation.to_string()).unwrap();
    for version in ["1", "2"] {
        let manifest = json!({"format_version":1,"id":"book","name":"Book","version":version,"attribution":"Example"});
        fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
        db.import(&pack).unwrap();
        let args = ["toc", "book", "--version", version];
        let toc = json(root, &args);
        if version == "1" {
            assert_eq!(toc, json(root, &["toc", "book"]));
        }
        let hits = json(
            root,
            &[
                "search",
                "geometry basics vec",
                "--source",
                "book",
                "--version",
                version,
            ],
        );
        assert_eq!(hits.as_array().unwrap().len(), 1);
        let id = hits[0]["id"].as_str().unwrap();
        let appendix = json(root, &["show", &format!("book@{version}:Appendix")]);
        assert_eq!(
            toc,
            json!([
                {"id":"start","parent":null,"depth":0,"title":"Geometry","target":null,"symbol_id":null},
                {"id":"chapter","parent":"start","depth":1,"title":"Basics","target":null,"symbol_id":null},
                {"id":"vectors","parent":"chapter","depth":2,"title":"Vectors","target":"index.html#vectors","symbol_id":id},
                {"id":"appendix","parent":null,"depth":0,"title":"Appendix","target":"index.html","symbol_id":appendix["id"]}
            ])
        );
        let page = json(root, &["show", id]);
        assert_eq!(page["version"], version);
        assert_eq!(page["fragment"], "vectors");
        let text = success(cli(root).args(args));
        assert!(text.starts_with(&format!(
            "Geometry\n  Basics\n    Vectors  {id}\nAppendix  "
        )));
    }
    let ambiguous = error(root, &["toc", "book", "--json"]);
    assert!(
        ambiguous.contains("--version")
            && ambiguous.contains("book  1")
            && ambiguous.contains("book  2")
    );
    assert!(error(root, &["toc", "book", "--version", "3"]).contains("not found"));
    assert!(error(root, &["toc", "missing"]).contains("not found"));
    assert!(db.last_page().unwrap().is_none());
    assert!(db.picker_recents(None).unwrap().is_empty());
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
        assert_eq!(hit["reference"], format!("{source_id}@1:run"));
        assert_eq!(
            doc,
            json(root, &["show", hit["reference"].as_str().unwrap()])
        );
    }
}

#[test]
fn show_lists_versions_and_overloads_instead_of_guessing() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let mut db = Library::open(root).unwrap();
    let pack = root.join("python.quickref");
    fs::create_dir_all(pack.join("pages")).unwrap();
    fs::write(pack.join("pages/index.html"), "<p>Dictionary</p>").unwrap();
    for version in ["3.13", "3.12"] {
        let manifest = json!({"format_version":1,"id":"python","name":"Python","version":version,"attribution":"Example"});
        fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
        let mut symbols =
            vec![json!({"name":"dict.get","kind":"Method","target":"index.html#get"})];
        if version == "3.12" {
            symbols
                .push(json!({"name":"dict.get","kind":"Method","target":"index.html#alternate"}));
        }
        fs::write(pack.join("symbols.json"), json!(symbols).to_string()).unwrap();
        db.import(&pack).unwrap();
    }
    let hits = json(root, &["search", "dict.get"]);
    let all = error(root, &["show", "python:dict.get", "--json"]);
    let overloads = error(root, &["show", "python@3.12:dict.get"]);
    assert!(all.contains("Ambiguous") && overloads.contains("Ambiguous"));
    assert!(!overloads.contains("python@3.13:dict.get"));
    assert_eq!(hits.as_array().unwrap().len(), 3);
    for hit in hits.as_array().unwrap() {
        let id = hit["id"].as_str().unwrap();
        let reference = hit["reference"].as_str().unwrap();
        assert!(all.contains(id) && all.contains(reference));
        let doc = json(root, &["show", id]);
        assert_eq!(doc["id"], id);
        if hit["version"] == "3.12" {
            assert!(overloads.contains(id) && overloads.contains(reference));
        } else {
            assert_eq!(doc, json(root, &["show", "python@3.13:dict.get"]));
        }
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
    for name in [
        "list", "toc", "search", "show", "discover", "install", "website", "skill",
    ] {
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
    error(root, &["toc", "orbit", "--json"]);
    error(root, &["show", "installed-1"]);
    error(root, &["show", "orbit:rotate"]);
    error(root, &["search", "rotate", "--limit", "0"]);
    error(root, &["search", "rotate", "--limit", "41"]);
    error(root, &["search", "rotate", "--version", "2"]);
    error(root, &["install", "invalid", "rust"]);
    error(root, &["install", "devdocs", "rust", "--version", "2"]);
    error(root, &["install", "dash", "Ruby"]);
    error(root, &["discover", "--provider", "dash"]);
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
            {"provider":"devdocs", "id":"ruby~4.0", "name":"Ruby", "version":"4.0.1", "size":123}
        ])
    );
    assert!(success(cli(root).args(["discover", "4.0"])).contains("ruby~4.0"));
    assert_eq!(json(root, &["discover", "no-such-docset"]), json!([]));
    assert!(error(root, &["install", "devdocs", "Ruby", "--json"]).contains("does not publish"));
    assert_eq!(json(root, &["list"]), json!([]));
    assert_eq!(json(root, &["discover", "--provider", "devdocs"]), results);
    fs::write(cache.join("devdocs-catalog.json"), "{").unwrap();
    assert!(error(root, &["discover", "--json"]).contains("DevDocs catalog"));
}

#[test]
fn website_help_and_invalid_requests_do_not_create_a_profile() {
    let temp = tempfile::tempdir().unwrap();
    let root = &temp.path().join("absent");
    let skill = success(cli(root).arg("skill"));
    for action in ["preview", "install"] {
        let help = success(cli(root).args(["website", action, "--help"]));
        assert!(
            help.contains("Examples") && help.contains("--json"),
            "{help}"
        );
        assert!(skill.contains(&format!("website {action}")));
        error(root, &["website", action]);
        let message = error(root, &["website", action, "file:///docs", "--json"]);
        assert!(message.starts_with("quickref-cli:"), "{message}");
    }
    let message = error(
        root,
        &["website", "install", "file:///docs", "--mode", "unknown"],
    );
    assert!(message.contains("--mode"), "{message}");
    assert!(!root.exists());
}
