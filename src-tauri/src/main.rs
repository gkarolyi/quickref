#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launch;
mod raycast;

use quickref_core::remote::InstallProgress;
use quickref_core::{BrowsePage, Docset, DocsetVersion, Document, Entry, Hit, Library, Source};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::ipc::Channel;
#[cfg(not(target_os = "linux"))]
use tauri::menu::{Menu, MenuItemBuilder, SubmenuBuilder};
use tauri::{Manager, State};

type CommandResult<T> = Result<T, String>;

struct AppLibrary {
    root: PathBuf,
    sample: Vec<Entry>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum SearchResults {
    Sample(Vec<Entry>),
    Installed(Vec<Hit>),
}

#[tauri::command]
fn search(
    query: &str,
    scope: Option<&str>,
    state: State<'_, AppLibrary>,
) -> CommandResult<SearchResults> {
    let library = Library::open(&state.root).map_err(|e| e.to_string())?;
    if !library.sources().map_err(|e| e.to_string())?.is_empty() {
        return library
            .search(query, scope)
            .map(SearchResults::Installed)
            .map_err(|e| e.to_string());
    }
    let explicit = query.trim().split_once(':').is_some_and(|(prefix, term)| {
        !term.starts_with(':')
            && state
                .sample
                .iter()
                .any(|entry| entry.source.eq_ignore_ascii_case(prefix))
    });
    let scoped = if !explicit && let Some(scope) = scope {
        format!("{scope}:{query}")
    } else {
        query.to_owned()
    };
    Ok(SearchResults::Sample(
        quickref_core::search(&state.sample, &scoped)
            .into_iter()
            .cloned()
            .collect(),
    ))
}

#[tauri::command]
fn sources(state: State<'_, AppLibrary>) -> CommandResult<Vec<Source>> {
    Library::open(&state.root)
        .and_then(|library| library.sources())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn browse_source(
    source: String,
    version: String,
    page: u32,
    state: State<'_, AppLibrary>,
) -> CommandResult<BrowsePage> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&root)
            .and_then(|library| library.browse(&source, &version, page))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_source(path: String, state: State<'_, AppLibrary>) -> CommandResult<Source> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(path.trim());
        if path.as_os_str().is_empty() {
            return Err("Enter a documentation path.".into());
        }
        Library::open(&root)
            .and_then(|mut library| library.import(path))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn docset_catalog(
    provider: String,
    refresh: bool,
    state: State<'_, AppLibrary>,
) -> CommandResult<Vec<Docset>> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&root)
            .and_then(|library| library.catalog(&provider, refresh))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn docset_versions(
    provider: String,
    id: String,
    state: State<'_, AppLibrary>,
) -> CommandResult<Vec<DocsetVersion>> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&root)
            .and_then(|library| library.versions(&provider, &id))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_docset(
    provider: String,
    id: String,
    version: Option<String>,
    progress: Channel<InstallProgress>,
    state: State<'_, AppLibrary>,
) -> CommandResult<Source> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut stage = "Preparing the download";
        Library::open(&root)
            .and_then(|mut library| {
                library.install_docset_with_progress(&provider, &id, version.as_deref(), |event| {
                    stage = match event {
                        InstallProgress::Preparing => "Preparing the download",
                        InstallProgress::Downloading { .. } => "Downloading documentation",
                        InstallProgress::Extracting if provider == "devdocs" => {
                            "Preparing documentation files"
                        }
                        InstallProgress::Extracting => "Extracting documentation",
                        InstallProgress::Installing => "Installing documentation files",
                        InstallProgress::Indexing => "Indexing symbols",
                    };
                    let _ = progress.send(event);
                })
            })
            .map_err(|e| format!("{stage} failed: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn document(id: String, state: State<'_, AppLibrary>) -> CommandResult<Document> {
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Library::open(&root)
            .and_then(|library| library.document(&id))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

// A sandboxed frame cannot bubble key events to the toolbar. Route these
// window-local shortcuts through the native layer as well as the parent UI.
fn run_shortcut(app: &tauri::AppHandle, id: &str) {
    let script = match id {
        "find-symbol" => "window.dispatchEvent(new Event('quickref-find'))",
        "open-settings" => "window.dispatchEvent(new Event('quickref-settings'))",
        "reader-back" => "window.dispatchEvent(new Event('quickref-back'))",
        "reader-forward" => "window.dispatchEvent(new Event('quickref-forward'))",
        "reader-larger" => "window.dispatchEvent(new Event('quickref-reader-larger'))",
        "reader-smaller" => "window.dispatchEvent(new Event('quickref-reader-smaller'))",
        _ => return,
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval(script);
    }
}

#[cfg(target_os = "linux")]
fn install_shortcuts(app: &tauri::App) -> tauri::Result<()> {
    use gtk::{
        gdk::{ModifierType as M, keys::constants as key},
        glib::Propagation,
        prelude::*,
    };
    let window = app
        .get_webview_window("main")
        .expect("configured main window")
        .gtk_window()?;
    let app = app.handle().clone();
    window.connect_key_press_event(move |_, event| {
        let mods = event.state()
            & (M::CONTROL_MASK | M::SHIFT_MASK | M::MOD1_MASK | M::SUPER_MASK | M::META_MASK);
        let shortcut = match (mods, event.keyval()) {
            (M::CONTROL_MASK, key::l) => "find-symbol",
            (M::CONTROL_MASK, key::comma) => "open-settings",
            (M::MOD1_MASK, key::Left) => "reader-back",
            (M::MOD1_MASK, key::Right) => "reader-forward",
            (mods, key::plus | key::KP_Add)
                if mods == M::CONTROL_MASK || mods == (M::CONTROL_MASK | M::SHIFT_MASK) =>
            {
                "reader-larger"
            }
            (M::CONTROL_MASK, key::equal) => "reader-larger",
            (M::CONTROL_MASK, key::minus | key::KP_Subtract) => "reader-smaller",
            _ => return Propagation::Proceed,
        };
        run_shortcut(&app, shortcut);
        Propagation::Stop
    });
    Ok(())
}

#[cfg(target_os = "macos")]
fn set_plus_key_equivalent() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventModifierFlags};
    use objc2_foundation::NSString;

    // Tauri's physical accelerator parser cannot express a literal '+'. AppKit
    // expects the character itself, independent of the Shift key or layout.
    let mtm = MainThreadMarker::new().expect("main-thread menu setup");
    let menu = NSApplication::sharedApplication(mtm).mainMenu();
    if let Some(item) = menu
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str("Documentation")))
        .and_then(|item| item.submenu())
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str("Increase Reading Size")))
    {
        item.setKeyEquivalent(&NSString::from_str("+"));
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    }
}

#[cfg(not(target_os = "linux"))]
fn install_shortcuts(app: &tauri::App) -> tauri::Result<()> {
    let menu = if cfg!(target_os = "macos") {
        Menu::default(app.handle())?
    } else {
        Menu::new(app)?
    };
    let settings = MenuItemBuilder::with_id("open-settings", "Settings…")
        .accelerator("CmdOrCtrl+Comma")
        .build(app)?;
    let find = MenuItemBuilder::with_id("find-symbol", "Search Symbols")
        .accelerator("CmdOrCtrl+L")
        .build(app)?;
    let back = MenuItemBuilder::with_id("reader-back", "Back")
        .accelerator("Alt+ArrowLeft")
        .build(app)?;
    let forward = MenuItemBuilder::with_id("reader-forward", "Forward")
        .accelerator("Alt+ArrowRight")
        .build(app)?;
    let larger = MenuItemBuilder::with_id("reader-larger", "Increase Reading Size")
        .accelerator("CmdOrCtrl+Equal")
        .build(app)?;
    let smaller = MenuItemBuilder::with_id("reader-smaller", "Decrease Reading Size")
        .accelerator("CmdOrCtrl+-")
        .build(app)?;
    menu.append(
        &SubmenuBuilder::new(app, "Documentation")
            .items(&[&settings, &find, &back, &forward, &larger, &smaller])
            .build()?,
    )?;
    app.set_menu(menu)?;
    #[cfg(target_os = "macos")]
    app.run_on_main_thread(set_plus_key_equivalent)?;
    #[cfg(not(target_os = "macos"))]
    app.hide_menu()?;
    Ok(())
}

#[tauri::command]
fn launch_symbol(id: String, state: State<'_, AppLibrary>) -> CommandResult<Option<Hit>> {
    let Some(id) = launch::symbol_id(&id) else {
        return Ok(None);
    };
    let Some(library) = Library::open_read_only(&state.root).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    library.symbol(id).map_err(|e| e.to_string())
}

fn main() {
    let context = tauri::generate_context!();
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--raycast") {
        let args: Vec<_> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
        if let Err(error) = raycast::run(&context.config().identifier, &args) {
            eprintln!("QuickRef: {error}");
            std::process::exit(1);
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::Builder::new().build())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            app.manage(AppLibrary {
                root: app.path().app_data_dir()?,
                sample: quickref_core::sample_library()?,
            });
            install_shortcuts(app)?;
            launch::install(app)?;
            Ok(())
        })
        .on_menu_event(|app, event| run_shortcut(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            search,
            sources,
            browse_source,
            import_source,
            docset_catalog,
            docset_versions,
            download_docset,
            document,
            launch::watch_launches,
            launch_symbol,
        ])
        .run(context)
        .expect("QuickRef could not start");
}
