use clap::{Arg, ArgAction, Command, builder::NonEmptyStringValueParser, value_parser};
use quickref_core::DEVDOCS;

fn value(name: &'static str) -> Arg {
    Arg::new(name).value_parser(NonEmptyStringValueParser::new())
}

fn plain() -> Arg {
    Arg::new("plain")
        .long("plain")
        .action(ArgAction::SetTrue)
        .conflicts_with("json")
        .help("Use plain text even on an interactive terminal (automatic when piped)")
}

pub fn cli() -> Command {
    Command::new("quickref-cli")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Look up offline documentation in the QuickRef desktop library")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(Arg::new("json").long("json").global(true).action(ArgAction::SetTrue)
            .help("Write one JSON value to stdout instead of human-readable text"))
        .after_help("Profile: QUICKREF_HOME, then QUICKREF_GPUI_HOME, then ~/.quickref-gpui.\n\
            list, toc, search and show work offline and do not change your reading history.\n\
            list, search and show style terminal output. Use --plain or NO_COLOR=1 to\n\
            disable styling. Pipes, redirected files and TERM=dumb use plain text by default.\n\
            discover, install and website may access the network.\n\
            Errors go to stderr with a nonzero exit.\n\n\
            Examples:\n  quickref-cli list\n  quickref-cli search 'HashMap' --json\n  quickref-cli help show")
        .subcommand(Command::new("list")
            .arg(plain())
            .about("List installed source IDs, versions and names (offline)")
            .after_help("Use an ID with search --source. JSON returns an array with id, version, name\n\
                and attribution; an empty library returns [].\n\n\
                Examples:\n  quickref-cli list\n  QUICKREF_HOME=./profile quickref-cli list --json"))
        .subcommand(Command::new("toc")
            .about("Browse an installed docset's table of contents in reading order (offline)")
            .arg(value("source").value_name("SOURCE").required(true)
                .help("Exact installed source ID from list"))
            .arg(value("version").long("version").value_name("VERSION")
                .help("Exact installed version; required if several versions are installed"))
            .after_help("JSON returns an array in preorder, with id, parent (null for roots), depth, title,\n\
                target and symbol_id. Use non-null symbol_id values with show. A docset without\n\
                a table of contents returns [].\n\n\
                Examples:\n  quickref-cli toc book\n  quickref-cli toc book --version 1 --json"))
        .subcommand(Command::new("search")
            .arg(plain())
            .about("Rank installed symbols and print references and IDs for show (offline)")
            .arg(value("query").value_name("QUERY").required(true)
                .help("Symbol or fuzzy query; try 'chapter symbol' for books. Optional source: prefix (up to 4096 bytes)"))
            .arg(value("source").long("source").value_name("ID")
                .help("Exact ID from list; treats colons in QUERY literally"))
            .arg(value("version").long("version").requires("source").value_name("VERSION")
                .help("Exact installed version from list; requires --source"))
            .arg(Arg::new("limit").long("limit").value_name("N").default_value("40")
                .value_parser(value_parser!(u8).range(1..=40)).help("Maximum number of results, 1 to 40"))
            .after_help("JSON returns an array of id, reference, name, kind, source_id (ID from list),\n\
                source (display name), version and imported. No matches returns []. Symbol IDs are\n\
                local to this profile. Older desktop versions can reuse IDs after removal.\n\
                Search again after an older desktop changes the library.\n\n\
                Examples:\n  quickref-cli search 'rust:HashMap' --limit 5\n  quickref-cli search 'HashMap::get' --source rust-collections --version 1.85.0 --json"))
        .subcommand(Command::new("show")
            .about("Read a symbol's documentation as terminal text, plain text or Markdown (offline)")
            .arg(plain().conflicts_with("markdown"))
            .arg(Arg::new("markdown").long("markdown").action(ArgAction::SetTrue)
                .help("Print Markdown with language-tagged code fences; with --json, add a markdown field"))
            .arg(value("id").value_name("REFERENCE_OR_ID").required(true)
                .help("SOURCE[@VERSION]:SYMBOL or an installed-N ID from search or toc"))
            .arg(Arg::new("no-pager").long("no-pager").action(ArgAction::SetTrue)
                .help("Print directly instead of paging long pages ($PAGER, default: less -RFX)"))
            .after_help("Use the source ID from list and the exact, case-sensitive symbol name. Only the\n\
                first colon separates them. If several entries match, show lists candidates on\n\
                stderr. Specify a version or use the installed ID for a particular overload.\n\n\
                Paging applies only to terminal text. Press q to quit less. Set PAGER='' to disable.\n\n\
            Show the indexed section and its subsections, or the page when no reliable section\n\
            is available. JSON includes the search fields (id, reference,\n\
                source_id), path, fragment (or null), attribution and text. If an older desktop\n\
                changed the library, search again: a reused ID can point to a different symbol.\n\n\
            Examples:\n  quickref-cli show 'rust:HashMap::entry' --markdown\n  quickref-cli show 'python@3.13:dict.get' --markdown --json\n  quickref-cli show installed-42"))
        .subcommand(Command::new("discover")
            .about("Find downloadable DevDocs docsets (may access the network)")
            .arg(value("query").value_name("QUERY").help("Case-insensitive substring of name, ID or version; omit to list all"))
            .arg(Arg::new("provider").long("provider").value_parser([DEVDOCS]).help("Catalog to search (default: devdocs)"))
            .arg(Arg::new("refresh").long("refresh").action(ArgAction::SetTrue).help("Download a fresh catalog instead of using the six-hour cache"))
            .after_help("Use the exact provider and ID with install. JSON returns an array with provider,\n\
                id, name, version and size in bytes (0 if unknown). DevDocs encodes versions in IDs.\n\n\
                Examples:\n  quickref-cli discover rust\n  quickref-cli discover ruby --provider devdocs --refresh --json"))
        .subcommand(Command::new("install")
            .about("Download, validate and index a docset in the shared desktop library")
            .arg(Arg::new("provider").required(true).value_parser([DEVDOCS]).help("Provider from discover"))
            .arg(value("id").value_name("ID").required(true).help("Exact, case-sensitive catalog ID from discover, not a URL or path"))
            .after_help("Requires a network connection and changes your library. Does not overwrite an\n\
                installed version. JSON returns the installed source as in list; its ID may\n\
                differ from the catalog ID.\n\n\
                Examples:\n  quickref-cli install devdocs rust\n  quickref-cli install devdocs go --json"))
        .subcommand(website())
        .subcommand(Command::new("skill")
            .about("Print the bundled agent skill without installing it or opening a profile")
            .after_help("Redirect stdout to SKILL.md in your agent's skill directory. With --json the\n\
                Markdown is returned as a JSON string.\n\n\
                Examples:\n  quickref-cli skill\n  quickref-cli skill > SKILL.md"))
}

fn website() -> Command {
    let url = value("url")
        .value_name("URL")
        .required(true)
        .help("Public HTTPS documentation URL");
    Command::new("website")
        .about("Preview or install a snapshot of a documentation website (online)")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .after_help("Preview the scope and version before installing. Both commands use the network.\n\n\
            Examples:\n  quickref-cli website preview https://actualbudget.org/docs/ --json\n  quickref-cli website install https://actualbudget.org/docs/")
        .subcommand(Command::new("preview")
            .about("Fetch a proposed snapshot plan without opening or changing the library")
            .arg(url.clone())
            .after_help("JSON returns url, scope, mode, name, version and id. Review these values and\n\
                pass any changes to website install. Preview does not save the plan.\n\n\
                Examples:\n  quickref-cli website preview https://guides.rubyonrails.org/\n  quickref-cli website preview https://pkg.go.dev/std --json"))
        .subcommand(Command::new("install")
            .about("Fetch a fresh plan, apply overrides and install in the shared library")
            .arg(url)
            .arg(Arg::new("diagnose-links").long("diagnose-links").action(clap::ArgAction::SetTrue)
                .help("Sample unresolved URLs on stderr (16 per page, 512 total; omits queries)"))
            .arg(value("scope").long("scope").value_name("URL")
                .help("Full same-origin URL containing the start page (not for Go)"))
            .arg(value("name").long("name").value_name("NAME").help("Display name in the library"))
            .arg(value("version").long("version").value_name("VERSION").help("Installed version label"))
            .arg(value("id").long("id").value_name("ID").help("Source ID for list, search and show"))
            .arg(Arg::new("mode").long("mode").value_name("MODE").value_parser(["site", "package", "module", "std"])
                .help("Use the preview mode or switch between package and module on pkg.go.dev"))
            .after_help("For Go, mode determines scope; std is only for the standard library.\n\
                Progress goes to stderr. JSON returns source, pages, assets, symbols and warnings.\n\
                Check warnings for missing content before relying on the snapshot.\n\n\
                Examples:\n  quickref-cli website install https://guides.rubyonrails.org/getting_started.html --scope https://guides.rubyonrails.org/\n  quickref-cli website install https://pkg.go.dev/golang.org/x/text/language --mode package --json"))
}
