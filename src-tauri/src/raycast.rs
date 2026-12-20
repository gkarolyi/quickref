use quickref_core::Library;
use std::{error::Error, io};

/// Called before Tauri starts so Raycast can query the library without opening a window.
pub fn run(identifier: &str, args: &[String]) -> Result<(), Box<dyn Error>> {
    let root = dirs::data_dir()
        .ok_or_else(|| io::Error::other("Cannot locate QuickRef's data directory"))?
        .join(identifier);
    let library = Library::open_read_only(&root)?;
    let stdout = io::stdout().lock();
    match args {
        [command] if command == "sources" => {
            let sources = library
                .map(|library| library.sources())
                .transpose()?
                .unwrap_or_default();
            serde_json::to_writer(stdout, &sources)?;
        }
        [command, query, scope] if command == "search" => {
            let scope = (!scope.is_empty()).then_some(scope.as_str());
            let hits = library
                .map(|library| library.search(query, scope))
                .transpose()?
                .unwrap_or_default();
            serde_json::to_writer(stdout, &hits)?;
        }
        _ => return Err("Usage: quickref --raycast sources | --raycast search QUERY SCOPE".into()),
    }
    Ok(())
}
