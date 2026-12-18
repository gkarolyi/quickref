# QuickRef development

- Use the commands in [README.md](README.md). Use mise to run the pinned Rust and Bun toolchains; do not introduce Node or npm for build or test tasks.
- Run `mise run check` after changes. For UI or IPC changes, also run `mise run smoke`; it drives the actual Linux desktop app and writes `artifacts/quickref.png`. Inspect that PNG when verifying visual changes.
- Keep tests offline and deterministic after dependency setup. Use the bundled fixture rather than downloading documentation or starting a desktop session.
