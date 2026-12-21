# QuickRef GPUI spike

This independent workspace uses `quickref-core` with a separate persistent desktop library in `~/.quickref-gpui` (override with `QUICKREF_GPUI_HOME`). Do not point it at the production app's profile. New libraries start empty. Orbit and Survey are used only by offline tests and captures; existing copies can be removed in Settings.

First run offers popular DevDocs sets, local import and **Skip for now**. Downloads start only on confirmation, with up to two installs at a time. **Continue to reader** opens scoped search on the first completed set while the rest install. Keep QuickRef running until the queue finishes. Settings → Discover loads both catalogs on entry, with All, DevDocs and Dash/Zeal filters. Refresh requests fresh catalogs. Startup and headless fixtures do not fetch catalogs. Discover → Popular reopens the chooser.

Use ⌘/Ctrl+, for Settings. The toolbar keeps global search and document Back/Forward available in Settings; opening a search result or using document history returns to the reader. Installed offers copyable source IDs. Import uses the native file/folder chooser. Appearance persists the colour scheme in the experiment profile. ⌘/Ctrl+Shift+P opens the command palette. ⌘/Ctrl+B toggles the outline. ⌘/Ctrl+[ and ] navigate document history.

In global search, type an installed language name such as `go`, check the suggested version, and press Tab to scope the next query. A known `source:query` prefix also works. ⌘/Ctrl+L (or **All docs**) widens an active lookup without clearing the query. ⌘/Ctrl+K searches the current document's version; if no document is open, it remembers the last selected version. Uninstalling that version clears the remembered scope.

The picker prioritizes exact names (including qualified names), then the final component of a qualified name, prefixes, substrings, and fuzzy matches. Camel-case and separator initials such as `hmgkv` match `HashMap::get_key_value`; the picker highlights the actual matched characters. With an empty query, up to four recently opened symbols appear before the rest, filtered to the current scope. Recent symbols persist across launches and are removed when their installation is removed.

Qualified names such as `io.Writer` in signatures and paragraphs can link to unambiguous index entries in the same installation. Explicit document links take precedence over inferred symbol links.

In Discover, choose **Versions** on a Dash result to request published releases and install a particular one. In Installed, **×** asks for confirmation before removing that version's offline copy. Offline tests exercise local import and removal, not live provider downloads.

Use ⌘/Ctrl+F or **Find on page** to search the open document and filter its outline. Enter and Shift+Enter wrap in either direction; Escape dismisses Find. Search is literal and case-insensitive within blocks, with a 10,000-match limit. Long matching text blocks use measured styled text to reveal the selected line, temporarily simplifying rich formatting. Image-bearing blocks and short tables may still highlight as a unit.

From the repository root use `mise run gpui:setup` once, `mise run gpui` for the desktop, `mise run gpui:test` for formatting and offline tests, or `mise run gpui:render` for the full suite and PNG captures (including the narrow `unified.png` layout). The two test tasks share a build cache. On Linux the render task defaults to Lavapipe if installed; set `VK_DRIVER_FILES` to override the ICD. To reclaim space, run `mise exec -- cargo clean --manifest-path experiments/gpui/Cargo.toml`.

From the repository root, on a machine with the [GPUI platform prerequisites](https://gpui.rs/docs/platforms/macos/) and a graphics session:

```sh
mise trust
mise install
cd experiments/gpui
mise exec -- rustc -V  # expect 1.100.1, pinned in the root mise.toml
mise exec -- cargo run --locked
```

If GPUI fails with E0658 for `slice_as_array` or `trim_prefix_suffix`, check the compiler used by Cargo (`mise exec -- cargo build -vv --locked`). An older compiler can report these standard-library APIs as unstable. Check for `RUSTC` or Cargo configuration overriding mise's compiler before changing dependencies; nightly is not required for these two APIs.

For a manual check, import a docset and open a symbol. Press ⌘K (Ctrl+K on Linux) to search within that docset, then Escape; the reader should not change. Repeat and press Enter to open a result, then Backspace to go back. ⌘L / Ctrl+L searches the whole library and preserves the active query.

```sh
# After dependency setup, no desktop needed
mise exec -- cargo check --locked --offline
mise exec -- cargo test --locked --offline --no-default-features
```

## Headless GPUI tests and screenshots

From `experiments/gpui`, run `mise exec -- cargo fetch --locked` once for dependencies. The keyboard test uses GPUI's simulated window. The optional screenshot test uses `HeadlessAppContext` and the platform's offscreen renderer, not a desktop screenshot tool.

```sh
mise exec -- cargo test --features ui-tests --frozen

# Ubuntu 26.04 ARM64: in addition to the project build prerequisites
# sudo apt install libxkbcommon-x11-dev mesa-vulkan-drivers fonts-dejavu-core
env -u DISPLAY -u WAYLAND_DISPLAY VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json \
  mise exec -- cargo test --features ui-tests --frozen --bin quickref-gpui capture_frames -- --ignored
```

Install the build prerequisites before compiling. On other Linux distributions adjust the Lavapipe ICD filename. On macOS try the same `mise exec` command without the Linux environment settings (Metal; not verified here).

The capture test writes empty reader, reader, picker, recent symbols, anchor, history, Library, onboarding, discovery, import and Find frames under `artifacts/gpui/`. Back restores the document and sidebar pixel for pixel (Forward becomes enabled). Returning from Library restores the entire frame. The narrow `unified.png` layout reserves room for native controls; it cannot verify AppKit.

## Search latency

Run `mise run gpui:bench-search` to measure warm SQLite lookup, ranking, and highlight range generation in a release build. The benchmark generates 100,000 symbols across four versions of a synthetic docset and reports 25 samples per query, with no timing assertions. It measures neither keystroke-to-paint latency nor document loading.

One ARM64 Linux run (p95 in ms):

| Scope | Browse | One character | Qualified exact | Fuzzy initials | Miss |
| --- | ---: | ---: | ---: | ---: | ---: |
| All 100,000 symbols | 0.03 | 15.68 | 17.12 | 11.60 | 9.45 |
| One 25,000-symbol version | 0.02 | 4.44 | 6.17 | 3.68 | 2.92 |

Indexed browsing reduced global empty-query p95 from 17.81 ms to 0.03 ms in this benchmark. Nonempty global queries still scan the index synchronously; these results do not establish that multi-docset libraries stay within a frame budget.

## Evidence and limits

Verified on ARM64 Linux with no display server or hardware GPU: session and document tests, keyboard and mouse interaction (including clipboard copy), and offscreen capture via Mesa Lavapipe. Opening the picker leaves the lower half of the rendered frame unchanged. The pointer test locates controls by GPUI debug selectors, not hard-coded coordinates or accessibility names. These checks do not exercise native OS input, accessibility, packaging or GPU performance.

Click the centered search field for all docs, or the sidebar source/version for its symbols. Use **Search all docs →** in the picker to widen a scoped query. Outline rows open their exact anchors. The shell components live in `src/chrome.rs`, with shared Tokyo Night roles in `src/theme.rs`.

The reader is native GPUI. `src/document.rs` consumes only the core's sanitized HTML and resolves wrapper, heading, and legacy named anchors to scrollable blocks. `src/article.rs` uses [GPUI Base TextView](https://gpui-kit.com/base/text-view/) for rich blocks, including embedded images, lists, tables, inline code and selectable text. There is no webview or general HTML/CSS engine. Links to anchors and local HTML pages navigate within the same installed version, including pages not in the symbol index. Explicit absolute HTTP(S) links open in the system browser; invalid links, other schemes and non-local image sources are stripped. Selection across blocks, nested table anchors and arbitrary docset fidelity are not established. Compare representative Dash and DevDocs pages before drawing conclusions about compatibility.

`src/syntax.rs` bundles Tree-sitter queries for Rust, Go, Python, JavaScript/JSX, TypeScript/TSX, Bash, C, C++, Java, JSON, HTML and CSS. For mixed-language pages, label examples with `<pre><code class="language-bash">…</code></pre>` or `data-language`. Unlabelled examples use the docset name or ID. Unknown languages and blocks over 16 KiB use plain code styling. The Rust collections fixture drives `reader.png` and `mixed-languages.png` (Rust and Bash); no grammars or documentation are downloaded at runtime for these captures.
