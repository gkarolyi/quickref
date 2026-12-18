# Tauri capabilities

[`library.json`](library.json) assigns the local-library permission to the `main` webview. The permission’s command list lives in [`../permissions/library.toml`](../permissions/library.toml).

Keep this directory in the repository: `tauri-build` watches it, and a missing directory can cause Cargo to rerun the build script on every build.
