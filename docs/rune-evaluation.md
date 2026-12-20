# Rune as a possible QuickRef frontend

**Recommendation: keep Tauri for now.** Rune looks promising for the app shell, but QuickRef's main job is to render imported HTML faithfully and offline. This was a source review of Rune [`dev` at `2d7ee3c`](https://github.com/anomalyco/rune/tree/2d7ee3cfe23437e70c7fe77074f4318e4ba937fc), not a prototype or performance benchmark. No migration was started.

## What fits

- Rune draws its own Rust UI rather than running a browser UI. QuickRef could reuse `quickref-core` (the SQLite library, importers, ranking, and document sanitization) without Tauri IPC for the shell. The Svelte toolbar, Settings, outline, and state/navigation logic would still need to be ported.
- Its desktop APIs cover a custom title bar with reserved space for native window controls. The [API index](https://github.com/anomalyco/rune/blob/dev/docs/api-index.md) documents `Cx::chrome_insets()`; the [examples](https://github.com/anomalyco/rune/blob/dev/examples/README.md) cover native menus, keyboard handling, and settings. We already get the Dash-style macOS title bar without changing frameworks.
- [Headless rendering](https://github.com/anomalyco/rune/blob/dev/crates/rune/README.md) can produce PNGs and accessibility/element trees with scripted input on a deterministic clock. That is attractive for repeatable shell tests, but it would not replace real desktop tests of an embedded reader, focus, or OS URL delivery. The [bundler](https://github.com/anomalyco/rune/blob/dev/crates/rune-cli/README.md) documents signed macOS bundles and protocol declarations; the [desktop API map](https://github.com/anomalyco/rune/blob/dev/ELECTRON.md) describes URL callbacks and single-instance delivery.

## What blocks a switch

QuickRef's reader renders sanitized Dash, Zeal, DevDocs and QuickRef pages in an opaque, script-disabled iframe. The browser handles HTML and code layout, inline assets, text selection, and deep anchors; the reader retains the old page until its replacement paints. Sandboxing prevents imported content from using the app's IPC, and sanitization and content policy keep it offline. A port would need to preserve that behavior, not merely show the same text.

Rune's [`NativeView`](https://github.com/anomalyco/rune/blob/2d7ee3cfe23437e70c7fe77074f4318e4ba937fc/crates/rune-shell/src/native_view/mod.rs) gives the app a slot for its own platform view; Rune does not supply the browser engine (see [#412](https://github.com/anomalyco/rune/issues/412)). A hybrid UI could host an app-owned WKWebView on macOS and would need a separate implementation on Windows. Linux does have X11 and Wayland hosting at the reviewed revision, but the [Wayland host explicitly cannot embed GTK/WebKitGTK](https://github.com/anomalyco/rune/blob/2d7ee3cfe23437e70c7fe77074f4318e4ba937fc/crates/rune-shell/src/native_view/linux/mod.rs) and has limitations around clipping and keyboard focus. Our working Linux reader uses WebKitGTK today. Rewriting document rendering as Rune widgets would avoid embedding but make HTML fidelity and accessibility a separate project.

Rune is also pre-release and its upstream recommends pinning a Git revision. There is no basis here to claim an improvement to QuickRef's startup or memory: a hybrid would still load a web engine, and Tauri already uses a system webview rather than bundling Chromium.

**If we revisit it:** first validate one imported fixture through an app-owned webview in a disposable prototype: exact anchors and assets, selectable text and keyboard/VoiceOver focus, no network or shell bridge from imported HTML, no blank frame on navigation, and a credible Linux/Wayland reader. Verify packaged Quicklinks and measure launch/search/reader performance against Tauri before considering a shell rewrite.
