//! Release-mode desktop benchmark. Run with `mise run bench:scale`.
use super::*;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn seed(root: &Path) {
    let pack = root.join("bench.quickref");
    fs::create_dir_all(pack.join("pages")).unwrap();
    fs::write(pack.join("pages/index.html"), "<p>API</p>").unwrap();
    let mut db = quickref_core::Library::open(root).unwrap();
    for version in 1..=4 {
        fs::write(pack.join("manifest.json"), format!(r#"{{"format_version":1,"id":"api","name":"API","version":"{version}","attribution":"Benchmark"}}"#)).unwrap();
        let symbols = (0..250_000).map(|i| {
            let class = ["HashMap", "HttpServer", "Buffer", "String", "Vec"][i % 5];
            let method = ["get_key_value", "get_mut", "insert", "remove", "with_capacity"][i / 5 % 5];
            let module = (version - 1) * 10_000 + i / 25;
            format!(r#"{{"name":"module{module}::{class}::{method}","kind":"Method","target":"index.html"}}"#)
        }).collect::<Vec<_>>().join(",");
        fs::write(pack.join("symbols.json"), format!("[{symbols}]")).unwrap();
        db.import(&pack).unwrap();
    }
}

fn footprint(root: &Path, stage: &str) {
    let bytes = fs::metadata(root.join("library.sqlite3")).unwrap().len();
    println!("{stage}: SQLite {bytes} bytes");
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status
            .lines()
            .filter(|s| s.starts_with("VmRSS:") || s.starts_with("VmHWM:"))
        {
            println!("{line}");
        }
    }
}

fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let n = samples.len();
    println!(
        "{label}: n={n} p50 {:?} p95 {:?}",
        samples[(n - 1) / 2],
        samples[(95 * n).div_ceil(100) - 1]
    );
}

#[test]
#[ignore = "informational million-symbol release benchmark"]
fn picker_scale() {
    // Keep import allocations out of the desktop process's high-water mark.
    const SEED: &str = "QUICKREF_SCALE_SEED";
    if let Some(root) = std::env::var_os(SEED) {
        return seed(Path::new(&root));
    }
    let mut session = Session::empty_fixture().unwrap();
    let root = session.root.clone();
    assert!(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::scale::picker_scale", "--ignored"])
            .env(SEED, &root)
            .status()
            .unwrap()
            .success()
    );
    session.refresh().unwrap();
    session.search(false, String::new()).unwrap();
    let mut cx = gpui::HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let window = cx
        .open_window(size(px(1140.), px(724.)), move |w, cx| {
            open_reader(session, w, cx)
        })
        .unwrap();
    cx.run_until_parked();
    footprint(&root, "ready");
    let mut first = vec![];
    let mut settled = vec![];
    for key in [
        "h",
        "m",
        "g",
        "k",
        "v",
        "backspace",
        "backspace",
        "backspace",
        "backspace",
        "backspace",
    ]
    .into_iter()
    .cycle()
    .take(50)
    {
        let start = Instant::now();
        cx.update_window(window.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        })
        .unwrap();
        cx.update_window(window.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        first.push(start.elapsed());
        cx.run_until_parked();
        cx.update_window(window.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        settled.push(start.elapsed());
        window
            .update(&mut cx, |r, _, _| {
                let p = r.session.picker.as_ref().unwrap();
                assert_eq!(p.results.len(), 40);
                if key == "v" {
                    assert_eq!(p.query, "hmgkv");
                }
            })
            .unwrap();
        if settled.len() == 1 {
            println!("first lookup {:?}", settled[0]);
            footprint(&root, "first lookup");
        }
    }
    report("typing first", first);
    report("typing settled", settled);
    for query in ["g", "module42::HashMap::get_mut", "hmgkv", "not_a_symbol"] {
        let mut samples = vec![];
        for _ in 0..20 {
            window
                .update(&mut cx, |r, _, cx| r.type_query(String::new(), cx).unwrap())
                .unwrap();
            cx.run_until_parked();
            let start = Instant::now();
            window
                .update(&mut cx, |r, _, cx| r.type_query(query.into(), cx).unwrap())
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            samples.push(start.elapsed());
            window
                .update(&mut cx, |r, _, _| {
                    assert!(r.error.is_none());
                    let hits = &r.session.picker.as_ref().unwrap().results;
                    assert_eq!(hits.is_empty(), query == "not_a_symbol");
                    if query.starts_with("module") {
                        assert_eq!(hits[0].hit.name, query);
                    }
                })
                .unwrap();
        }
        report(query, samples);
    }
    footprint(&root, "end");
}
