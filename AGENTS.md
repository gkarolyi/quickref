# QuickRef development

- Use the commands in [README.md](README.md). Use mise to run the pinned Rust and Bun toolchains; do not introduce Node or npm for build or test tasks.
- Run `mise run check` after changes. For UI or IPC changes, also run `mise run smoke`: it drives the real Tauri/WebKitGTK app against Vite, without recompiling Rust for frontend-only edits. Inspect `artifacts/quickref.png` when verifying visual changes. Use `mise run smoke:packaged` for changes to embedded assets or production-only desktop behavior, not routine UI iteration.
- Keep tests offline and deterministic after dependency setup. Use the bundled fixture rather than downloading documentation or starting a desktop session.
