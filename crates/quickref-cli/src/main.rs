mod command;
mod pager;
mod section;
mod terminal;
mod text;
mod website;

use clap::ArgMatches;
use quickref_core::{DEVDOCS, Docset, Hit, Library, Source, profile_dir};
use serde::Serialize;
use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args = command::cli().get_matches();
    match run(&args) {
        Ok(output) => {
            if let Some(show) = args.subcommand_matches("show")
                && !args.get_flag("json")
                && !show.get_flag("no-pager")
                && pager::display(&output)
            {
                return ExitCode::SUCCESS;
            }
            if let Err(error) = io::stdout().lock().write_all(output.as_bytes())
                && error.kind() != io::ErrorKind::BrokenPipe
            {
                eprintln!("quickref-cli: {error}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quickref-cli: {}", text::terminal(error.to_string()));
            ExitCode::FAILURE
        }
    }
}

fn output(json: bool, value: impl Serialize, human: impl FnOnce() -> String) -> Result<String> {
    if json {
        Ok(serde_json::to_string(&value)? + "\n")
    } else {
        Ok(text::terminal(human()) + "\n")
    }
}

fn rows<T>(items: &[T], empty: &str, format: fn(&T) -> String) -> String {
    if items.is_empty() {
        empty.to_owned()
    } else {
        items.iter().map(format).collect::<Vec<_>>().join("\n")
    }
}

fn source(s: &Source) -> String {
    format!("{}  {}  {}", s.id, s.version, s.name)
}

#[derive(Serialize)]
struct Symbol {
    #[serde(flatten)]
    hit: Hit,
    reference: String,
}

impl Symbol {
    fn new(hit: Hit) -> Self {
        // Pack versions are free-form; a colon would start the symbol name.
        let reference = if hit.version.contains(':') {
            format!("{}:{}", hit.source_id, hit.name)
        } else {
            format!("{}@{}:{}", hit.source_id, hit.version, hit.name)
        };
        Self { hit, reference }
    }

    fn row(&self) -> String {
        let h = &self.hit;
        format!(
            "{}  {} ({}) — {} {}",
            h.id, self.reference, h.kind, h.source, h.version
        )
    }
}

fn run(args: &ArgMatches) -> Result<String> {
    let json = args.get_flag("json");
    let (command, args) = args.subcommand().expect("subcommand required");
    let arg = |key: &str| args.get_one::<String>(key).map(String::as_str);
    if command == "skill" {
        let help = command::cli().render_help();
        let skill = format!(
            "{}\n\n## Command overview (`quickref-cli --help`)\n\n```text\n{}\n```\n",
            include_str!("../SKILL.md").trim_end(),
            help.to_string().trim_end(),
        );
        return if json {
            Ok(serde_json::to_string(&skill)? + "\n")
        } else {
            Ok(skill)
        };
    }

    if command == "website" {
        return website::run(args, json);
    }

    let root = profile_dir()?;
    let styled = || !json && !args.get_flag("plain") && terminal::enabled();
    match command {
        "list" => {
            let sources = Library::open_read_only(&root)?
                .map(|db| db.sources())
                .transpose()?
                .unwrap_or_default();
            if styled() && !sources.is_empty() {
                return Ok(terminal::sources(&sources));
            }
            output(json, &sources, || {
                rows(
                    &sources,
                    "No installed docsets. Try quickref-cli discover.",
                    source,
                )
            })
        }
        "toc" => toc(&root, arg("source").unwrap(), arg("version"), json),
        "search" => {
            let query = arg("query").unwrap();
            if query.trim().is_empty() || query.len() > 4096 {
                return Err("Supply a nonblank search query of at most 4096 bytes.".into());
            }
            let scope = arg("source").map(|id| (id, arg("version")));
            let limit = *args.get_one::<u8>("limit").unwrap();
            let hits: Vec<_> = Library::open_read_only(&root)?
                .map(|db| db.search_picker_in(query, scope))
                .transpose()?
                .unwrap_or_default()
                .into_iter()
                .take(limit.into())
                .map(|m| Symbol::new(m.hit))
                .collect();
            if styled() && !hits.is_empty() {
                return Ok(terminal::hits(&hits));
            }
            output(json, &hits, || {
                rows(
                    &hits,
                    "No matching symbols. Check quickref-cli list.",
                    Symbol::row,
                )
            })
        }
        "show" => show(
            &root,
            arg("id").unwrap(),
            json,
            args.get_flag("markdown"),
            styled(),
        ),
        "discover" => discover(
            &root,
            arg("query").unwrap_or_default(),
            args.get_flag("refresh"),
            json,
        ),
        "install" => {
            let installed =
                Library::open(&root)?.install_docset(DEVDOCS, arg("id").unwrap(), None)?;
            output(json, &installed, || {
                format!("Installed {}", source(&installed))
            })
        }
        _ => unreachable!("unknown subcommand"),
    }
}

#[derive(Serialize)]
struct TocEntry<'a> {
    id: &'a str,
    parent: Option<&'a str>,
    depth: usize,
    title: &'a str,
    target: Option<&'a str>,
    symbol_id: Option<String>,
}

fn toc(root: &Path, id: &str, version: Option<&str>, json: bool) -> Result<String> {
    let db =
        Library::open_read_only(root)?.ok_or("No installed docsets. Try quickref-cli discover.")?;
    let sources: Vec<_> = db
        .sources()?
        .into_iter()
        .filter(|s| s.id == id && version.is_none_or(|v| s.version == v))
        .collect();
    let selected = match sources.as_slice() {
        [] => {
            return Err(
                format!("Installed docset not found: {id}. Check quickref-cli list.").into(),
            );
        }
        [only] => only,
        _ => {
            return Err(format!(
                "Ambiguous source {id}. Retry toc with --version:\n{}",
                rows(&sources, "", source)
            )
            .into());
        }
    };
    let nodes = db.navigation(id, &selected.version)?;
    let mut path = Vec::new();
    let mut entries = Vec::with_capacity(nodes.len());
    for node in &nodes {
        let parent = node.parent.as_deref();
        while !path.is_empty() && path.last().copied() != parent {
            path.pop();
        }
        entries.push(TocEntry {
            id: &node.id,
            parent,
            depth: path.len(),
            title: &node.title,
            target: node.target.as_deref(),
            symbol_id: node.symbol_id.map(|id| format!("installed-{id}")),
        });
        path.push(node.id.as_str());
    }
    output(json, &entries, || {
        rows(
            &entries,
            "No table of contents. Try quickref-cli search.",
            |entry| {
                let mut line = "  ".repeat(entry.depth) + entry.title;
                if let Some(link) = entry.symbol_id.as_deref().or(entry.target) {
                    line.push_str("  ");
                    line.push_str(link);
                }
                line
            },
        )
    })
}

#[derive(Serialize)]
struct Page {
    #[serde(flatten)]
    symbol: Symbol,
    path: String,
    fragment: Option<String>,
    attribution: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    markdown: Option<String>,
}

fn resolve(db: &Library, target: &str) -> Result<String> {
    let matches: Vec<_> = db
        .show_candidates(target)?
        .into_iter()
        .map(Symbol::new)
        .collect();
    match matches.as_slice() {
        [] => {
            Err(format!("Installed symbol not found: {target}. Check quickref-cli search.").into())
        }
        [only] => Ok(only.hit.id.clone()),
        _ => {
            let candidates = rows(&matches, "", Symbol::row);
            Err(format!(
                "Ambiguous reference {target}. Retry show with a specific version or installed ID:\n{candidates}"
            ).into())
        }
    }
}

fn show(root: &Path, target: &str, json: bool, markdown: bool, styled: bool) -> Result<String> {
    let db =
        Library::open_read_only(root)?.ok_or("No installed docsets. Try quickref-cli discover.")?;
    let mut doc = db.document(&resolve(&db, target)?, None)?;
    if let Some(html) = section::select(&doc) {
        doc.html = html;
    }
    let hit = doc.linked_symbol.ok_or("Installed symbol not found")?;
    if styled
        && !markdown
        && let Ok(body) = text::markdown(&doc.html, &hit.source, &hit.source_id)
    {
        let mut location = doc.path;
        if let Some(fragment) = doc.fragment {
            location.push('#');
            location.push_str(&fragment);
        }
        return Ok(terminal::page(
            &Symbol::new(hit),
            &location,
            &doc.attribution,
            &body,
        ));
    }
    let markdown = markdown
        .then(|| text::markdown(&doc.html, &hit.source, &hit.source_id))
        .transpose()?;
    if !json && let Some(body) = markdown {
        return Ok(body + "\n");
    }
    let page = Page {
        symbol: Symbol::new(hit),
        markdown,
        path: doc.path,
        fragment: doc.fragment,
        attribution: doc.attribution,
        text: text::page(&doc.html),
    };
    output(json, &page, || {
        let fragment = page
            .fragment
            .as_ref()
            .map(|f| format!("#{f}"))
            .unwrap_or_default();
        format!(
            "{}\n{}{}\n\n{}\n\n{}",
            page.symbol.row(),
            page.path,
            fragment,
            page.text,
            page.attribution
        )
    })
}

#[derive(Serialize)]
struct Offer {
    provider: &'static str,
    id: String,
    name: String,
    version: String,
    size: u64,
}

fn discover(root: &Path, query: &str, refresh: bool, json: bool) -> Result<String> {
    let db = Library::open(root)?;
    let query = query.to_lowercase();
    let mut results = vec![];
    let entries = db
        .catalog(DEVDOCS, refresh)
        .map_err(|e| format!("DevDocs catalog: {e}"))?;
    for Docset {
        id,
        name,
        version,
        size,
        ..
    } in entries
    {
        if [&name, &id, &version]
            .iter()
            .any(|s| s.to_lowercase().contains(&query))
        {
            results.push(Offer {
                provider: DEVDOCS,
                id,
                name,
                version,
                size,
            });
        }
    }
    results.sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.id.clone()));
    output(json, &results, || {
        rows(&results, "No matching docsets.", |o| {
            format!("{}  {}  {}  {}", o.provider, o.id, o.name, o.version)
        })
    })
}
