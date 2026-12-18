# QuickRef

QuickRef is a free, open-source, offline documentation browser for macOS, Windows, and Linux. Inspired by [Dash](https://kapeli.com/dash), [DevDocs](https://devdocs.io/), and [Zeal](https://zealdocs.org/), it aims to make API lookups fast and custom documentation easy to add.

The first milestone: import a standard Dash `.docset` and an independently built QuickRef pack, then use the keyboard to search across them, scope with `source:query`, and jump to the exact section offline. QuickRef packs contain a versioned manifest, static pages and assets, and a symbol index—not executable plugins.

[Import documentation or build your own pack](docs/packs.md). The worked example can be built and imported without modifying QuickRef.

## Stack and development

- **Rust + SQLite** for import and search, shared by the desktop app and CLI. **Tauri 2 + Svelte/TypeScript + Vite** for the desktop UI.
- **Bun** is the only required JavaScript tooling runtime and package manager. **mise** pins Bun and Rust and runs project tasks; no Makefile needed.
- **ARM64 Linux in Lima** is the first headless development target.

### Develop in Lima

One-time system setup on Ubuntu 26.04 (older Ubuntu releases call `webkitgtk-webdriver` `webkit2gtk-driver`):

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev webkitgtk-webdriver xvfb xauth dbus-daemon
sudo snap install chromium  # or use an installed browser via BUN_CHROME_PATH
```

From the repository root:

```sh
mise trust && mise install && mise run setup
mise run check  # Rust tests, Svelte types, and headless Chromium keyboard test
mise run smoke  # Real Tauri/WebKitGTK app in Xvfb; writes artifacts/quickref.png
mise run build  # Release binary; no installer
```

`mise run dev` is for an interactive desktop. The headless tasks need neither a desktop session nor Node. Set `QUICKREF_SCREENSHOT` to override the screenshot path.
