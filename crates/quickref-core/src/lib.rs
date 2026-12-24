mod archive;
mod format;
mod http;
mod links;
mod navigation;
pub mod notation;
pub mod remote;
mod render;
mod store;
mod symbol_search;
pub mod syntax;
pub mod website;

pub use format::{Manifest, build_pack, validate_pack};
pub use links::{DocumentLink, LocalTarget};
pub use navigation::NavigationNode;
pub use remote::{DEVDOCS, Docset, DocsetVersion};
pub use store::{BrowsePage, Document, Hit, Library, PickerCache, Source};
pub use symbol_search::SymbolMatch;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    CrawlStopped(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}: {1}")]
    File(std::path::PathBuf, #[source] std::io::Error),
    #[error("SQLite index: {0}")]
    Sql(#[from] rusqlite::Error),
}

type Result<T> = std::result::Result<T, Error>;

/// Shared desktop and command-line library and preferences directory.
pub fn profile_dir() -> Result<std::path::PathBuf> {
    if let Some(path) =
        std::env::var_os("QUICKREF_HOME").or_else(|| std::env::var_os("QUICKREF_GPUI_HOME"))
    {
        return Ok(path.into());
    }
    std::env::home_dir()
        .map(|home| home.join(".quickref-gpui"))
        .ok_or_else(|| invalid("No home directory; set QUICKREF_HOME"))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn at<T>(path: impl AsRef<std::path::Path>, result: std::io::Result<T>) -> Result<T> {
    result.map_err(|error| Error::File(path.as_ref().to_owned(), error))
}
