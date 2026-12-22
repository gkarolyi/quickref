use crate::{Result, output, source, text};
use clap::ArgMatches;
use quickref_core::{
    Library, profile_dir,
    website::{Plan, Progress, Report, install, preview},
};

pub fn run(args: &ArgMatches, json: bool) -> Result<String> {
    let (command, args) = args.subcommand().expect("website subcommand required");
    let mut plan = preview(args.get_one::<String>("url").unwrap(), &|| false)?;
    if command == "preview" {
        return output(json, &plan, || {
            format!(
                "URL: {}\nScope: {}\nMode: {}\nName: {}\nVersion: {}\nID: {}",
                plan.url, plan.scope, plan.mode, plan.name, plan.version, plan.id
            )
        });
    }

    apply_overrides(&mut plan, args)?;
    let mut library = Library::open(&profile_dir()?)?;
    let report = install(&mut library, &plan, &mut progress, &|| false)?;
    report_output(&report, json)
}

fn apply_overrides(plan: &mut Plan, args: &ArgMatches) -> Result<()> {
    if plan.mode != "site" && args.contains_id("scope") {
        return Err("Go scope is determined by --mode, not --scope.".into());
    }
    if let Some(mode) = args.get_one::<String>("mode")
        && *mode != plan.mode
        && !matches!(
            (plan.mode.as_str(), mode.as_str()),
            ("package", "module") | ("module", "package")
        )
    {
        return Err(format!("Cannot change --mode from {} to {mode}.", plan.mode).into());
    }
    for (key, field) in [
        ("scope", &mut plan.scope),
        ("mode", &mut plan.mode),
        ("name", &mut plan.name),
        ("version", &mut plan.version),
        ("id", &mut plan.id),
    ] {
        if let Some(value) = args.get_one::<String>(key) {
            field.clone_from(value);
        }
    }
    Ok(())
}

fn progress(update: Progress) {
    eprintln!(
        "{} pages, {} pending, {} assets: {}",
        update.pages,
        update.pending,
        update.assets,
        text::terminal(update.url)
    );
}

fn report_output(report: &Report, json: bool) -> Result<String> {
    output(json, report, || {
        let mut message = format!(
            "Installed {}\n{} pages, {} assets, {} symbols",
            source(&report.source),
            report.pages,
            report.assets,
            report.symbols
        );
        for warning in &report.warnings {
            message.push_str("\nWarning: ");
            message.push_str(warning);
        }
        message
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(plan: &mut Plan, flags: &[&str]) -> Result<()> {
        let matches = crate::command::cli().try_get_matches_from(
            ["quickref-cli", "website", "install", &plan.url]
                .into_iter()
                .chain(flags.iter().copied()),
        )?;
        let website = matches.subcommand_matches("website").unwrap();
        apply_overrides(plan, website.subcommand_matches("install").unwrap())
    }

    #[test]
    fn website_install_edits_site_metadata_and_scope_without_changing_the_seed() {
        let mut plan = Plan {
            url: "https://example.org/docs/start/".into(),
            scope: "https://example.org/docs/start/".into(),
            mode: "site".into(),
            id: "example".into(),
            name: "Example".into(),
            version: "latest".into(),
        };
        edit(
            &mut plan,
            &[
                "--scope",
                "https://example.org/docs/",
                "--id",
                "guide",
                "--name",
                "Guide",
                "--version",
                "2",
            ],
        )
        .unwrap();
        assert_eq!(plan.url, "https://example.org/docs/start/");
        assert_eq!(plan.scope, "https://example.org/docs/");
        assert_eq!(plan.mode, "site");
        assert_eq!(plan.id, "guide");
        assert_eq!(plan.name, "Guide");
        assert_eq!(plan.version, "2");
        assert!(edit(&mut plan, &["--mode", "package"]).is_err());
    }

    #[test]
    fn website_install_switches_go_package_and_module_but_not_std_or_scope() {
        let mut plan = Plan {
            url: "https://pkg.go.dev/example.org/tools/cli".into(),
            scope: "https://pkg.go.dev/example.org/tools/cli".into(),
            mode: "package".into(),
            id: "tools".into(),
            name: "Tools".into(),
            version: "v1.0.0".into(),
        };
        edit(&mut plan, &["--mode", "module"]).unwrap();
        assert_eq!(plan.mode, "module");
        assert_eq!(plan.version, "v1.0.0");
        assert!(edit(&mut plan, &["--scope", "https://pkg.go.dev/"]).is_err());
        assert!(edit(&mut plan, &["--mode", "std"]).is_err());
        edit(&mut plan, &["--mode", "package"]).unwrap();
        assert_eq!(plan.mode, "package");
    }

    #[test]
    fn website_install_reports_counts_and_warnings_as_text_or_one_json_value() {
        let report = Report {
            source: quickref_core::Source {
                id: "guide".into(),
                name: "Guide".into(),
                version: "2".into(),
                attribution: "Example".into(),
            },
            pages: 3,
            assets: 4,
            symbols: 5,
            warnings: vec!["Skipped \x1b[31mimage".into()],
        };
        let text = report_output(&report, false).unwrap();
        assert!(text.contains("3 pages, 4 assets, 5 symbols"));
        assert!(text.contains("Warning: Skipped") && !text.contains('\x1b'));
        let json = report_output(&report, true).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value, serde_json::json!(report));
    }
}
