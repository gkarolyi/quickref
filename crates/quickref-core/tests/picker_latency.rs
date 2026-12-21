//! Offline warm-query benchmark. Run with `mise run gpui:bench-search`.
use quickref_core::Library;
use rusqlite::{Connection, params};
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "informational release-mode benchmark; no wall-clock assertion"]
fn picker_latency() {
    let profile = tempfile::tempdir().unwrap();
    let library = Library::open(profile.path()).unwrap();
    // Seed the real schema directly so repeated runs don't time pack generation,
    // validation, or reading the document. Each installation has 25,000 symbols.
    let mut sqlite = Connection::open(profile.path().join("library.sqlite3")).unwrap();
    let tx = sqlite.transaction().unwrap();
    for version in 1..=4 {
        tx.execute(
            "INSERT INTO sources VALUES (?1,'api','API',?2,'Synthetic benchmark',?3)",
            params![version, version.to_string(), format!("pack-bench{version}")],
        )
        .unwrap();
    }
    {
        let mut insert = tx
            .prepare("INSERT INTO symbols(source_key,name,folded,kind,page) VALUES (?1,?2,?3,'Method','api.html')")
            .unwrap();
        for source in 1..=4 {
            for i in 0..25_000 {
                let class = ["HashMap", "HttpServer", "Buffer", "String", "Vec"][i % 5];
                let method = [
                    "get_key_value",
                    "get_mut",
                    "insert",
                    "remove",
                    "with_capacity",
                ][i / 5 % 5];
                let name = format!("module{}::{class}::{method}", i / 25);
                insert
                    .execute(params![source, name, name.to_lowercase()])
                    .unwrap();
            }
        }
    }
    tx.commit().unwrap();
    let installations = library.sources().unwrap();
    for (scope_name, scope) in [
        ("global (100k)", None),
        ("scoped (25k)", installations.first()),
    ] {
        for (label, query) in [
            ("browse", ""),
            ("short", "g"),
            ("exact", "module42::HashMap::get_mut"),
            ("fuzzy", "hmgkv"),
            ("miss", "not_a_symbol"),
        ] {
            let warmup = library.search_picker(query, scope).unwrap();
            assert_eq!(warmup.is_empty(), label == "miss");
            if label == "exact" {
                assert_eq!(warmup[0].hit.name, query);
            }
            let mut samples = [0.0f64; 25];
            for sample in &mut samples {
                let start = Instant::now();
                black_box(library.search_picker(query, scope).unwrap());
                *sample = start.elapsed().as_secs_f64() * 1000.;
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{scope_name:14} {label:7} p50 {:6.2} ms   p95 {:6.2} ms",
                samples[12], samples[23]
            );
        }
    }
}
