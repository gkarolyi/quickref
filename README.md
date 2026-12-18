# QuickRef

QuickRef is a free, open-source, offline documentation browser for macOS, Windows, and Linux. Inspired by [Dash](https://kapeli.com/dash), [DevDocs](https://devdocs.io/), and [Zeal](https://zealdocs.org/), it aims to make API lookups fast and custom documentation easy to add.

The first milestone: import a standard Dash `.docset` and an independently built QuickRef pack, then use the keyboard to search across them, scope with `source:query`, and jump to the exact section offline. QuickRef packs contain a versioned manifest, static pages and assets, and a symbol index—not executable plugins.

## Stack and development

- **Rust + SQLite** for import and search, shared by the desktop app and CLI. **Tauri 2 + Svelte/TypeScript + Vite** for the desktop UI.
- **Bun** is the only required JavaScript tooling runtime and package manager. **mise** pins Bun and Rust and runs project tasks; no Makefile needed.
- **ARM64 Linux in Lima** is the first headless development target. `mise run check` will run core tests and frontend checks, including keyboard tests with `Bun.WebView` and Chromium. `mise run smoke` will exercise the real Tauri app and WebKitGTK under Xvfb. `mise run build` will build the desktop app. These tasks are planned, not yet implemented.
