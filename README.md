# QuickRef

QuickRef is a free, open-source, keyboard-first browser for offline developer documentation. The native desktop app uses GPUI, with a Rust and SQLite core for searching and importing Dash/Zeal docsets, DevDocs sets, and [QuickRef packs](docs/packs.md).

![QuickRef displaying Rust documentation with the scoped symbol picker open](screenshots/picker.png)

## Install

See [GitHub Releases](https://github.com/gkarolyi/quickref/releases) for downloads. The macOS disk image is ad-hoc signed, not notarized; [build and install locally](docs/macos-release.md) if macOS blocks the downloaded copy. On Linux, unpack the archive for your architecture and run `quickref` from a graphical session. The Linux release builds target Ubuntu 24.04; use a system with Vulkan drivers and the X11 or Wayland runtime libraries.

To build from source, install [mise](https://mise.jdx.dev/installing-mise.html) and your platform's build dependencies:

- **macOS:** Full Xcode with the Metal compiler (`xcrun --sdk macosx metal --version`). If the compiler component is missing, run `xcodebuild -downloadComponent MetalToolchain`.
- **Ubuntu/Debian:** `sudo apt install build-essential pkg-config libfontconfig1-dev libfreetype6-dev libssl-dev libwayland-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libxkbcommon-x11-dev`. Install a Vulkan driver for your GPU or `mesa-vulkan-drivers` for software rendering.

```sh
git clone https://github.com/gkarolyi/quickref.git
cd quickref
mise trust
mise install
mise run install
```

`mise run install` installs `QuickRef.app` in `~/Applications` on macOS or `quickref` in `~/.local/bin` on Linux. Both platforms also install `quickref-cli` in `~/.local/bin`; add that directory to your `PATH`. Set `QUICKREF_INSTALL_DIR` to put both in a different directory. To update, check out the release you want and rerun the install task. Windows packaging and support are not verified for this release.

## Use QuickRef

First launch starts with an empty library. Install popular docsets from onboarding, use **Settings → Discover** to browse the DevDocs and Dash catalogs, or **Settings → Import** to open a local pack. Downloads require a connection; installed documentation works offline.

To open or install a docset without leaving the reader, press **⌘Shift+P / Ctrl+Shift+P** and type its name. Pick **Open** for an installed version. If the catalogs haven't loaded yet, select **Search docset catalogs** to load DevDocs and Dash, then choose **Install**. The palette shows progress and opens the new docset when ready. Esc dismisses the palette without cancelling a download or switching pages when it finishes.

With documentation installed, QuickRef opens global search over the last page you viewed. Press Esc to resume reading. Click the docset name in the outline to browse installed versions. **Settings → Help** lists keyboard shortcuts.

| Shortcut (macOS / Linux) | Action |
| --- | --- |
| Control+Option+Space / Ctrl+Alt+Space | [Summon the running app](docs/shortcut.md) and search globally (macOS and Linux/X11) |
| ⌘L / Ctrl+L | Search all installed docsets |
| ⌘K / Ctrl+K | Search the current docset version |
| Tab | Accept a suggested scope or choose among matching docsets and versions |
| ↑/↓, Enter, Esc | Select, open the exact result, or dismiss the picker |
| ⌘F / Ctrl+F | Find text on the current page; Enter / Shift+Enter cycle matches |
| ⌘B / Ctrl+B | Toggle the outline |
| ⌘[ / Ctrl+[ and ⌘] / Ctrl+] | Back and forward |
| ⌘Shift+P / Ctrl+Shift+P | Open the command palette |
| ⌘, / Ctrl+, | Open Settings |
| ⌘ or Ctrl with + / − / 0 | Increase, decrease, or reset reader text size |
| ? | Open keyboard shortcut help in the reader |

Search also accepts `source:query`. The picker favors exact matches, highlights fuzzy matches, and shows recent symbols when the query is empty. The library and preferences live in `~/.quickref-gpui` to preserve existing native profiles; set `QUICKREF_HOME` to use a different directory. `v0.1.0` does not automatically migrate old desktop profiles or support the old Quicklink handoff. The [final legacy release](https://github.com/gkarolyi/quickref/releases/tag/v0.0.1) remains available. Reimport your docsets into the native library as needed.

See [reader behavior and limits](docs/native-reader.md), [pack authoring](docs/packs.md), and [planned work](TODO.md).

## Terminal and agents

`quickref-cli` uses the same `QUICKREF_HOME` as the desktop app, even when the app isn't running. For a terminal-only build, run `mise exec -- cargo build --release --locked -p quickref-cli`.

```sh
quickref-cli list
quickref-cli search 'HashMap::entry' --limit 5
quickref-cli show 'rust:HashMap::entry'
quickref-cli show 'python@3.13:dict.get' --json
quickref-cli show installed-9         # substitute a result ID from search
quickref-cli search 'get' --source rust --json  # use a source ID from list
quickref-cli help search
```

These lookups work offline and don't change your history. `show` prints the full page with the symbol's fragment. Use `SOURCE:SYMBOL` or `SOURCE@VERSION:SYMBOL` with an installed source ID from `list` and an exact, case-sensitive symbol name. Only the first colon separates the source from the symbol. If several entries match, `show` lists candidates instead of choosing one. Specify a version or use an `installed-N` ID to select a particular overload.

`search` prints both forms, and `search --json` and `show --json` include both `reference` and `id`. IDs are local to this profile; search again after changing libraries or using an older desktop build. With `--json`, a search with no matches returns `[]`. Errors go to stderr with nonzero status.

In a terminal, `show` opens long pages in `$PAGER` (default: `less -FX`; press `q` to quit). Use `show --no-pager` or set `PAGER=''` to disable paging. Short pages, redirected output and JSON print directly.

```sh
quickref-cli discover rust --provider devdocs
quickref-cli install devdocs rust    # provider and exact catalog ID from discover
```

Catalog discovery can access the network. Installation downloads and indexes a docset in the shared library. Refocus the desktop window to pick up new installations. Run `quickref-cli help <command>` for version selection, cache refresh and examples.

`quickref-cli skill` prints the [offline lookup skill](crates/quickref-cli/SKILL.md) with the installed CLI's `--help` output appended. Save it as `quickref/SKILL.md` in your agent's skills directory. For example, if your agent uses `~/.agents/skills`:

```sh
mkdir -p ~/.agents/skills/quickref
quickref-cli skill > ~/.agents/skills/quickref/SKILL.md
```

## Develop

After `mise trust && mise install`, fetch dependencies once with `mise run setup`:

```sh
mise run dev           # launch QuickRef
mise run check         # formatting, core tests, simulated GPUI interaction
mise run render        # render offline screenshots into artifacts/gpui/
mise run bench:search  # offline search-latency benchmark
mise run bench:paint   # headless key-to-paint benchmark
mise run build         # target/release/{quickref,quickref-cli}
```

Core import and safety tests use bundled offline fixtures. Headless GPUI captures on Linux need a Vulkan implementation and fonts (for example, `mesa-vulkan-drivers` and `fonts-dejavu-core`). If available, the render task selects Lavapipe; set `VK_DRIVER_FILES` to override that choice. These captures do not test native OS integration or hardware performance.
