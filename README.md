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

This installs `QuickRef.app` in `~/Applications` on macOS or `quickref` in `~/.local/bin` on Linux. Set `QUICKREF_INSTALL_DIR` to install elsewhere. To update, check out the release you want and rerun the install task. Windows packaging and support are not verified for this release.

## Use QuickRef

First launch starts with an empty library. Install popular docsets from onboarding, use **Settings → Discover** to browse the DevDocs and Dash catalogs, or **Settings → Import** to open a local pack. Downloads require a connection; installed documentation works offline.

With documentation installed, QuickRef opens global search over the last page you viewed. Press Esc to resume reading. Click the docset name in the outline to browse installed versions. **Settings → Help** lists keyboard shortcuts.

| Shortcut (macOS / Linux) | Action |
| --- | --- |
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

## Develop

After `mise trust && mise install`, fetch dependencies once with `mise run setup`:

```sh
mise run dev           # launch QuickRef
mise run check         # formatting, core tests, simulated GPUI interaction
mise run render        # render offline screenshots into artifacts/gpui/
mise run bench:search  # offline search-latency benchmark
mise run bench:paint   # headless key-to-paint benchmark
mise run build         # release binary at target/release/quickref
```

Core import and safety tests use bundled offline fixtures. Headless GPUI captures on Linux need a Vulkan implementation and fonts (for example, `mesa-vulkan-drivers` and `fonts-dejavu-core`). If available, the render task selects Lavapipe; set `VK_DRIVER_FILES` to override that choice. These captures do not test native OS integration or hardware performance.
