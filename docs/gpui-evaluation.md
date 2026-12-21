# GPUI for a native QuickRef rewrite

**Recommendation: shortlist GPUI for a native shell, but keep Tauri in production.** GPUI makes a macOS-first experiment credible; it doesn't yet give us a cross-platform replacement for the imported-document reader. This is a source and documentation review, not a prototype or benchmark. No migration was started.

## What GPUI buys us

[GPUI](https://gpui.rs/) draws the interface on the GPU from Rust element trees. It's native in the sense that it runs without a browser for the shell and integrates with OS windows, menus and input; most controls are custom-drawn, not AppKit or WinUI widgets. Zed is a useful reference for the kind of keyboard-first UI QuickRef needs: search with source scoping, grouped results, a symbol outline, and a compact toolbar. [Actions and key bindings](https://gpui.rs/docs/concepts/actions/) give a menu item, toolbar button, and shortcut a shared action. [AccessKit integration](https://gpui.rs/docs/app/accessibility/) is available, but labels, state, focus behavior, and reader-to-shell traversal still need implementation and testing.

We could reuse `quickref-core` (SQLite, ranking, catalog, importers, and document sanitization) and preserve the Raycast CLI and URL contracts. We'd have to port the Svelte views, navigation state and focus behavior, and replace the Tauri-specific packaging, protocol registration, and running-instance handoff. GPUI also has different build requirements: [full Xcode and Metal tools](https://gpui.rs/docs/platforms/macos/) for the documented macOS build and a [compatible graphics stack](https://gpui.rs/docs/platforms/linux/) on Linux. The current macOS toolbar already has native traffic lights, so chrome alone isn't a reason to rewrite.

## Two ways to handle documentation

| Approach | What works | What we would have to prove |
| --- | --- | --- |
| **Native shell, embedded HTML reader** | Keep browser layout, selectable text, tables, code, images and in-page anchors. GPUI's [upstream macOS example](https://github.com/zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd/crates/gpui/examples/native_view.rs) actually composites a WKWebView with a GPUI palette over the page and hands keyboard focus back. That's a useful starting point for QuickRef's search and Settings overlays. | Keep the current isolation: sanitized, offline documents with no scripts or shell bridge, exact anchor navigation, and no blank frame on page changes. [GPUI Kit's experimental Wry adapter](https://gpui-kit.com/docs/webview/) documents Linux WebKitGTK hosting on X11/XWayland, **not native Wayland**, even though GPUI's shell supports Wayland. Its Windows WebView2 path also has overlay limitations. Those are limitations of the reviewed adapter, not proof that no other integration is possible. |
| **Native shell and native reader** | Avoid a webview entirely. A structured document model could work well for QuickRef-owned packs. [GPUI Kit's TextView](https://gpui-kit.com/base/text-view/) already does Markdown and common HTML, including tables, images, code blocks, and selection. | Dash/Zeal and DevDocs supply HTML, not a shared structured document format. Import would become a conversion pipeline, with explicit rules for layout, assets, legacy named anchors, links, selection and accessibility. Treating a simple HTML renderer as a browser replacement risks silent formatting and navigation regressions. Test representative real docsets before making any compatibility promise. |

## The experiment I'd run next, if approved

Build a disposable macOS shell with the existing Rust core, then open one imported Dash/Zeal fixture at an exact deep anchor in an app-owned WKWebView. Prove that search and Settings overlay the page, keyboard focus and VoiceOver move between shell and reader, back/forward preserves the expected page, and imported content remains offline and isolated. Verify cold and warm `quickref://` handoff in a packaged build. Compare cold launch to usable search, key-to-results latency, and time to first painted document against Tauri on the same machine; a hybrid still loads WebKit, so faster startup or lower memory isn't a given.

Before any cross-platform commitment, demonstrate a credible native Wayland reader and verify Windows overlay/focus behavior. If the actual goal is **zero webviews**, run a separate rendering experiment against a small corpus of existing docsets rather than treating it as a shell port.

See also the [Rune evaluation](rune-evaluation.md) for a comparison point.
