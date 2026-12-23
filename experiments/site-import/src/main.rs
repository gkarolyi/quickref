//! Offline representation probe; no GPUI, networking or user profile.
use html_to_markdown_rs::{ConversionOptions, convert, types::DocumentStructure};
use quickref_core::Library;
use scraper::{Html, Selector};
use serde_json::json;
use std::{collections::HashMap, fs, hint::black_box, path::Path, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[allow(dead_code)]
#[path = "../../../crates/quickref/src/document.rs"]
mod document;
// Share the reader's plain-text normalization, without its desktop rasterizer.
#[allow(unexpected_cfgs)]
#[path = "../../../crates/quickref/src/math.rs"]
mod math;

fn pages() -> Result<Vec<(String, String)>> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let tmp = tempfile::tempdir()?;
    let pack = tmp.path().join("probe.quickref");
    let root = pack.join("pages");
    fs::create_dir_all(root.join("api"))?;
    fs::create_dir(root.join("assets"))?;
    fs::copy(
        fixtures.join("orbit.quickref/pages/assets/axes.png"),
        root.join("assets/axes.png"),
    )?;
    fs::copy(
        fixtures.join("fidelity.quickref/manifest.json"),
        pack.join("manifest.json"),
    )?;
    let mut symbols = vec![];
    for (source, target) in [
        ("fidelity.quickref/pages/index.html", "index.html"),
        ("fidelity.quickref/pages/examples.html", "examples.html"),
        (
            "orbit.quickref/pages/api/rotation guide.html",
            "api/rotation.html",
        ),
        ("rust.quickref/pages/map.html", "map.html"),
        ("rust.quickref/pages/entry.html", "entry.html"),
        (
            "legacy-dash/Contents/Resources/Documents/compass guide.html",
            "legacy.html",
        ),
    ] {
        fs::copy(fixtures.join(source), root.join(target))?;
        symbols.push(json!({"name": target, "kind":"Page", "target":target}));
    }
    let dom = Html::parse_document(include_str!("../components.html"));
    let main = dom.select(&Selector::parse("main")?).next().unwrap();
    fs::write(root.join("components.html"), main.html())?;
    symbols.push(json!({"name":"components.html","kind":"Page","target":"components.html"}));
    fs::write(pack.join("symbols.json"), serde_json::to_vec(&symbols)?)?;
    let mut library = Library::open(&tmp.path().join("library"))?;
    library.import(&pack)?;
    let hits = library.search("", None)?;
    assert_eq!(hits.len(), symbols.len());
    let mut pages = vec![];
    for hit in hits {
        let html = library.document(&hit.id, None)?.html;
        assert!(
            !["Chrome", "Untrusted", "example.invalid"]
                .iter()
                .any(|s| html.contains(s))
        );
        pages.push((hit.name, html));
    }
    Ok(pages)
}

fn native(html: &str) -> (Vec<document::Block>, HashMap<String, usize>) {
    let mut anchors = HashMap::new();
    let (blocks, _) = document::parse_indexed(html, "", &mut anchors).unwrap();
    (blocks, anchors)
}

fn structured(html: &str) -> DocumentStructure {
    convert(
        html,
        ConversionOptions {
            include_document_structure: true,
            ..Default::default()
        },
    )
    .unwrap()
    .document
    .unwrap()
}

fn bench<T>(pages: &[(String, String)], parse: fn(&str) -> T) {
    let run = || {
        for (_, html) in pages {
            black_box(parse(black_box(html)));
        }
    };
    for _ in 0..20 {
        run();
    }
    let mut samples = [0; 101];
    for sample in &mut samples {
        let start = Instant::now();
        run();
        *sample = start.elapsed().as_micros();
    }
    samples.sort_unstable();
    println!("corpus µs median={} p95={}", samples[50], samples[95]);
    // Memory stress only: repeat the map body, including duplicate ids.
    let body = &pages.iter().find(|(name, _)| name == "map.html").unwrap().1;
    let large = body.repeat(200);
    let rss = || {
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            for line in status.lines().filter(|s| s.starts_with("VmHWM:")) {
                println!("{line}");
            }
        }
    };
    rss();
    black_box(parse(&large));
    rss();
}

fn main() -> Result<()> {
    let pages = pages()?;
    match std::env::args().nth(1).as_deref() {
        Some("native") => bench(&pages, native),
        Some("tree") => bench(&pages, structured),
        _ => {
            for (name, html) in pages {
                let (blocks, anchors) = native(&html);
                let tree = structured(&html);
                let rows = blocks
                    .iter()
                    .map(|b| json!([b.tag, b.text, b.language, b.html]))
                    .collect::<Vec<_>>();
                println!(
                    "{}",
                    json!({
                        "name": name, "html": html, "tree_bytes": serde_json::to_vec(&tree)?.len(),
                        "tree": tree, "anchors": anchors, "blocks": rows
                    })
                );
            }
        }
    }
    Ok(())
}
