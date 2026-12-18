#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use quickref_core::Entry;

#[tauri::command]
fn search(query: &str, library: tauri::State<'_, Vec<Entry>>) -> Vec<Entry> {
    quickref_core::search(&library, query)
        .into_iter()
        .cloned()
        .collect()
}

fn main() {
    tauri::Builder::default()
        .manage(quickref_core::sample_library().expect("bundled sample library must be valid"))
        .invoke_handler(tauri::generate_handler![search])
        .run(tauri::generate_context!())
        .expect("QuickRef could not start");
}
