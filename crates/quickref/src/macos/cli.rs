use super::Result;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};

pub(crate) const TITLE: &str = "Install Command Line Tool";

fn link(exe: &Path, bin: &Path) -> Result<PathBuf> {
    let dir = exe.parent().ok_or("Cannot locate QuickRef.app")?;
    let cli = dir.join("quickref-cli");
    if !dir.ends_with("Contents/MacOS")
        || !dir
            .parent()
            .and_then(Path::parent)
            .is_some_and(|app| app.extension().is_some_and(|s| s == "app"))
    {
        return Err("Run the installed QuickRef.app to install the command line tool.".into());
    }
    if exe.starts_with("/Volumes") || exe.iter().any(|s| s == "AppTranslocation") {
        return Err(
            "Move QuickRef.app to Applications and reopen it before installing the tool.".into(),
        );
    }
    if !fs::symlink_metadata(&cli).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    {
        return Err(
            "The bundled quickref-cli executable is missing. Reinstall QuickRef.app.".into(),
        );
    }
    fs::create_dir_all(bin)?;
    let dest = bin.join("quickref-cli");
    // symlink(2) fails atomically on conflicts, including dangling links.
    match symlink(&cli, &dest) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if !dest.is_symlink()
                || fs::canonicalize(&dest).ok().as_ref() != Some(&fs::canonicalize(&cli)?)
            {
                return Err(format!("{} already exists. Move it aside before installing the bundled CLI. Nothing was replaced.", dest.display()).into());
            }
        }
        Err(e) => return Err(format!("Cannot link {}: {e}", dest.display()).into()),
    }
    Ok(dest)
}

fn install() -> Result<PathBuf> {
    let home = std::env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or("Cannot locate your home folder")?;
    link(&std::env::current_exe()?, &home.join(".local/bin"))
}

pub(crate) fn run(window: &mut gpui::Window, cx: &mut gpui::App) {
    let (level, title, message) = match install() {
        Ok(path) => (
            gpui::PromptLevel::Info,
            "Command Line Tool Installed",
            format!(
                "{} links to QuickRef.app.\n\nRun quickref-cli --help in Terminal. If the command isn't found, add ~/.local/bin to your PATH.",
                path.display()
            ),
        ),
        Err(err) => (
            gpui::PromptLevel::Warning,
            "Could Not Install Command Line Tool",
            err.to_string(),
        ),
    };
    drop(window.prompt(level, title, Some(&message), &["OK"], cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_is_repeatable_and_never_replaces_conflicts() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("QuickRef.app/Contents/MacOS");
        fs::create_dir_all(&dir)?;
        let exe = dir.join("quickref");
        let cli = dir.join("quickref-cli");
        let bin = tmp.path().join(".local/bin");
        assert!(link(&exe, &bin).is_err());
        fs::write(&cli, "v1")?;
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755))?;
        let dest = link(&exe, &bin)?;
        assert_eq!(fs::read_link(&dest)?, cli);
        assert_eq!(link(&exe, &bin)?, dest);
        fs::write(&cli, "v2")?;
        assert_eq!(fs::read_to_string(&dest)?, "v2");
        fs::remove_file(&dest)?;
        fs::write(&dest, "unrelated")?;
        assert!(link(&exe, &bin).is_err());
        assert_eq!(fs::read_to_string(&dest)?, "unrelated");
        fs::remove_file(&dest)?;
        symlink("missing", &dest)?;
        assert!(link(&exe, &bin).is_err());
        assert_eq!(fs::read_link(&dest)?, Path::new("missing"));
        Ok(())
    }
}
