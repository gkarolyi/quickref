# QuickRef

QuickRef is a free, open-source, offline documentation browser for macOS, Windows, and Linux. Inspired by [Dash](https://kapeli.com/dash), [DevDocs](https://devdocs.io/), and [Zeal](https://zealdocs.org/), it aims to make API lookups fast and custom documentation easy to add.

Open **Settings** with **⌘+,** on macOS or **Ctrl+,** on Windows/Linux. Browse symbols by installed version, use **Discover** to download documentation from DevDocs or Dash/Zeal, or use **Import** to add a local Dash `.docset` or QuickRef pack. To search only one source, type its name (for example `go`), press **Tab** on the suggestion, then type your query. `source:query` also works. QuickRef packs contain a versioned manifest, static pages and assets, and a symbol index—not executable plugins.

Use **⌘+ / ⌘−** on macOS, or **Ctrl++ / Ctrl+−** on Linux, to change the reading size without resizing the toolbar or symbol outline.

On macOS, the native close, minimize, and zoom buttons share the toolbar with search and navigation. Drag the empty toolbar area to move the window. Windows and Linux keep their system title bars.

See the [screenshot gallery](screenshots/README.md) for the reader, search, Settings, and macOS toolbar.

[Discover or import documentation, or build your own pack](docs/packs.md). The worked example can be built and imported without modifying QuickRef.

### Raycast Quicklinks (macOS)

Install and open the updated `QuickRef.app` once so macOS knows which app handles `quickref://`. In Raycast, run **Create Quicklink** and use one of these links:

| Name | Link |
| --- | --- |
| Search QuickRef | `quickref://search?q={argument}` |
| Search Go in QuickRef | `quickref://search?scope=go&q={argument}` |

Replace `go` with the **Source ID** shown in **Settings → Installed**. A Quicklink opens QuickRef with the matching symbols; press **Enter** to open the selected result. To try the same handoff without Raycast, run `open 'quickref://search?scope=go&q=http.Get'`.

### Raycast extension (macOS)

The optional [local extension](raycast/README.md) shows QuickRef results **inside Raycast**. Search all installed docsets or pick a docset in the filter, then press **Enter** to open the exact symbol and version in QuickRef. No server or network access is needed for search.

Planned work and follow-up investigations are tracked in [TODO.md](TODO.md).

## Install

- **macOS:** Install the Xcode command-line tools (`xcode-select --install`) and mise (`brew install mise`).
- **Ubuntu/Debian:** [Install mise](https://mise.jdx.dev/installing-mise.html), then run `sudo apt install git build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev`.

Then build and install QuickRef for your user (the first build takes a few minutes):

```sh
git clone https://github.com/gkarolyi/quickref.git
cd quickref
mise trust
mise install
mise run install
```

On **macOS**, launch QuickRef from `~/Applications` or run `open "$HOME/Applications/QuickRef.app"`. No Apple Developer account is needed. On **Linux**, run `~/.local/bin/quickref` (or `quickref` if that directory is on your `PATH`). To update, run `git pull --ff-only` and `mise run install` again. To uninstall, remove the installed app or binary; your documentation library is stored separately.

See [QuickRef on macOS](docs/macos-release.md) for the optional GitHub build artifact.

## Stack and development

- **Rust + SQLite** for import and search, shared by the desktop app and CLI. **Tauri 2 + Svelte/TypeScript + Vite** for the desktop UI.
- **Bun** is the only required JavaScript tooling runtime and package manager. **mise** pins Bun and Rust and runs project tasks; no Makefile needed.
- **ARM64 Linux in Lima** is the first headless development target.

### Develop in Lima

One-time system setup on Ubuntu 26.04 (older Ubuntu releases call `webkitgtk-webdriver` `webkit2gtk-driver`):

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev webkitgtk-webdriver xvfb xauth dbus-daemon libxtst6
sudo snap install chromium  # or use an installed browser via BUN_CHROME_PATH
```

From the repository root:

```sh
mise trust && mise install && mise run setup
mise run check  # Rust tests, Svelte types, and headless Chromium keyboard test
mise run smoke           # Fast UI/IPC test in real Tauri/WebKitGTK under Xvfb
mise run smoke:packaged  # Rebuild and test the binary with embedded frontend assets
mise run build  # Release binary; no installer
```

Use `mise run smoke` for normal UI iteration. It serves the current frontend with Vite and reuses Cargo's dev build when only Svelte, TypeScript, or CSS changes. Stop `mise run dev` first if it is using Vite's port (1420). Use `mise run smoke:packaged` to verify changes to asset embedding or production-only desktop behavior.

Both smoke tasks exercise real IPC and save screenshots of Settings: Installed (`artifacts/quickref.png`), Discover (`artifacts/quickref-settings-discover.png`), and Import (`artifacts/quickref-settings-import.png`). They also capture all-docset and scoped Quicklink searches (`artifacts/quickref-quicklink-{all,scoped}.png`) and the exact reader location opened from the Raycast extension's search helper (`artifacts/quickref-raycast-handoff.png`). Set `QUICKREF_SCREENSHOT` to override the Installed screenshot path; the other screenshots go in the same directory. The headless tasks need neither a desktop session nor Node.

For an opt-in live check, run `QUICKREF_LIVE_DOCSETS=1 mise run smoke`. It downloads Rails and Go from DevDocs into a temporary profile, reopens their documentation after a restart, and writes `artifacts/quickref-{discovery,downloaded,rails,go}.png`. The default check and desktop smoke runs do not contact documentation providers.

Run `QUICKREF_LIVE_DASH=Boost mise run smoke:packaged` to time a large Dash download and install in a temporary profile. The test reports stage transitions, checks that the installed symbols can be browsed, and saves `artifacts/quickref-dash-download.png` if the server reports a total and the test catches the transfer in progress.
