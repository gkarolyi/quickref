# QuickRef development

- Use the commands in [README.md](README.md) with the mise-pinned Rust toolchain.
- Run `mise run check` after changes, and `mise run render` for UI changes. Inspect the affected captures under `artifacts/gpui/`; offscreen tests do not verify OS window integration.
- Keep tests offline and deterministic after dependency setup. Use the bundled fixtures rather than downloading docs or starting a desktop session for automated tests.
