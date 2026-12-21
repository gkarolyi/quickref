# QuickRef GPUI spike

This is an independent Cargo workspace, not a replacement for the desktop app. It imports the bundled Orbit pack and Survey Dash docset into a fresh temporary `quickref-core` library. No user database or network access is needed after dependency setup.

From the repository root, on a machine with the [GPUI platform prerequisites](https://gpui.rs/docs/platforms/macos/) and a graphics session:

```sh
cd experiments/gpui
mise exec -- cargo run --locked
```

Start on `rotate`. Press ⌘K (Ctrl+K on Linux), type `axis`, then Escape. The reader should not change. Repeat and press Enter to open `rotateAxis`, then Backspace to go back. Try ⌘L / Ctrl+L and `rotate`, then use arrows and Enter to choose Survey's namesake. Check for the paragraph about true north. Switching K/L while searching preserves the query.

```sh
# After dependency setup, no desktop needed
mise exec -- cargo check --locked --offline
mise exec -- cargo test --locked --offline --no-default-features
```

## Evidence and limits

The GPUI 0.3 desktop target type-checked on ARM64 Linux. The three offline tests exercise the session, not the GPUI event loop. They cover all six fixture targets, including encoded IDs and a legacy named anchor, scoped cancellation, commit, Back and empty results. This VM had no GPU device or Vulkan driver. No window, packaged binary, accessibility tree or performance comparison was verified.

The prototype draws **one section** from the core's sanitized HTML as native text. The Orbit diagram becomes an alt-text placeholder. This is a concrete fidelity loss, not a substitute for WebKit. No general HTML layout, selection, mouse-driven navigation, clipboard, IME, scroll restoration or Quicklink handoff is implemented. Search runs synchronously and filters version after the 40-result core limit; the tiny fixtures cannot validate ranking at scale.

Next: run the keyboard sequence on a Mac, compare the diagram and anchor against Tauri, and test a WKWebView under the centered picker as described in the [evaluation](../../docs/gpui-evaluation.md). Check focus transfer and automation via accessible names before measuring latency. Do not infer toolkit speed from this reduced reader.
