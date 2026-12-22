use clap::{Arg, ArgAction, Command, builder::NonEmptyStringValueParser, value_parser};
use quickref_core::{DASH, DEVDOCS};

fn value(name: &'static str) -> Arg {
    Arg::new(name).value_parser(NonEmptyStringValueParser::new())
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
            list, search and show work offline and do not change your reading history.\n\
            discover and install may access the network. Errors go to stderr with a nonzero exit.\n\n\
            Examples:\n  quickref-cli list\n  quickref-cli search 'HashMap' --json\n  quickref-cli help show")
        .subcommand(Command::new("list")
            .about("List installed source IDs, versions and names (offline)")
            .after_help("Use an ID with search --source. JSON returns an array with id, version, name\n\
                and attribution; an empty library returns [].\n\n\
                Examples:\n  quickref-cli list\n  QUICKREF_HOME=./profile quickref-cli list --json"))
        .subcommand(Command::new("search")
            .about("Rank installed symbols and print references and IDs for show (offline)")
            .arg(value("query").value_name("QUERY").required(true)
                .help("Symbol or fuzzy query, optionally prefixed by source: (up to 4096 bytes)"))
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
            .about("Read an installed symbol's full page as plain text (offline)")
            .arg(value("id").value_name("REFERENCE_OR_ID").required(true)
                .help("SOURCE[@VERSION]:SYMBOL or an installed-N ID from search"))
            .arg(Arg::new("no-pager").long("no-pager").action(ArgAction::SetTrue)
                .help("Print directly instead of paging long pages ($PAGER, default: less -FX)"))
            .after_help("Use the source ID from list and the exact, case-sensitive symbol name. Only the\n\
                first colon separates them. If several entries match, show lists candidates on\n\
                stderr. Specify a version or use the installed ID for a particular overload.\n\n\
                Paging applies only to terminal text. Press q to quit less. Set PAGER='' to disable.\n\n\
                One page may cover multiple symbols. JSON includes the search fields (id, reference,\n\
                source_id), path, fragment (or null), attribution and text. If an older desktop\n\
                changed the library, search again: a reused ID can point to a different symbol.\n\n\
                Examples (use installed sources or a result ID):\n  quickref-cli show 'rust:HashMap::entry'\n  quickref-cli show 'python@3.13:dict.get' --json\n  quickref-cli show installed-42"))
        .subcommand(Command::new("discover")
            .about("Find downloadable DevDocs and Dash docsets (may access the network)")
            .arg(value("query").value_name("QUERY").help("Case-insensitive substring of name, ID or version; omit to list all"))
            .arg(Arg::new("provider").long("provider").value_parser([DEVDOCS, DASH]).help("Search only this catalog (default: both)"))
            .arg(Arg::new("refresh").long("refresh").action(ArgAction::SetTrue).help("Download fresh catalogs instead of using the six-hour cache"))
            .after_help("Use the exact provider and ID with install. JSON returns an array with provider,\n\
                id, name, version and size in bytes (0 if unknown). If a catalog fails, retry\n\
                with --provider to query just one.\n\n\
                Examples:\n  quickref-cli discover rust\n  quickref-cli discover ruby --provider devdocs --refresh --json"))
        .subcommand(Command::new("install")
            .about("Download, validate and index a docset in the shared desktop library")
            .arg(Arg::new("provider").required(true).value_parser([DEVDOCS, DASH]).help("Provider from discover"))
            .arg(value("id").value_name("ID").required(true).help("Exact, case-sensitive catalog ID from discover, not a URL or path"))
            .arg(value("version").long("version").value_name("DASH_VERSION").help("Dash feed version (default: newest available); DevDocs encodes versions in IDs"))
            .after_help("Requires a network connection and changes your library. Does not overwrite an\n\
                installed version. JSON returns the installed source as in list; its ID may\n\
                differ from the catalog ID.\n\n\
                Examples:\n  quickref-cli install devdocs rust\n  quickref-cli install dash Go --json"))
        .subcommand(Command::new("skill")
            .about("Print the bundled agent skill without installing it or opening a profile")
            .after_help("Redirect stdout to SKILL.md in your agent's skill directory. With --json the\n\
                Markdown is returned as a JSON string.\n\n\
                Examples:\n  quickref-cli skill\n  quickref-cli skill > SKILL.md"))
}
