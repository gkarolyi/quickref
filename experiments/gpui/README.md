# QuickRef GPUI spike

This is an independent Cargo workspace, not a replacement for the desktop app. It imports the bundled Orbit pack and Survey Dash docset into a fresh temporary `quickref-core` library. No user database or network access is needed after dependency setup.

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

Start on `rotate`. Press ⌘K (Ctrl+K on Linux), type `axis`, then Escape. The reader should not change. Repeat and press Enter to open `rotateAxis`, then Backspace to go back. Try ⌘L / Ctrl+L and `rotate`, then use arrows and Enter to choose Survey's namesake. Check for the paragraph about true north. Switching K/L while searching preserves the query.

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

The capture test writes `reader.png`, `picker.png`, `anchor.png` and `back.png` under the repository's `artifacts/gpui/`. It checks that opening the picker and following an anchor produce distinct frames, and that Back restores the first frame pixel for pixel within that run. This does not compare against a reference design.

## Evidence and limits

Verified on ARM64 Linux with no display server or hardware GPU: session and document tests, keyboard and mouse interaction (including clipboard copy), and offscreen capture via Mesa Lavapipe. Opening the picker leaves the lower half of the rendered frame unchanged. The pointer test locates controls by GPUI debug selectors, not hard-coded coordinates or accessibility names. These checks do not exercise native OS input, accessibility, packaging or GPU performance.

Click the centered search field for all docs, or the sidebar source/version for its symbols. From Orbit, search for `bearing`: the scoped picker has no matches. Click **Search all docs →** to keep the query, then click the Survey result and go Back. Outline rows also open their exact anchors. The shell components live in `src/chrome.rs`, with shared Tokyo Night roles in `src/theme.rs`.

The reader is native GPUI. `src/document.rs` consumes only the core's sanitized HTML and resolves wrapper, heading, and legacy named anchors to scrollable blocks. `src/article.rs` uses [GPUI Base TextView](https://gpui-kit.com/base/text-view/) for rich blocks, including embedded images, lists, tables, inline code and selectable text. There is no webview or general HTML/CSS engine. The core strips link destinations and non-local image sources. Selection across blocks, very large documents, nested table anchors and arbitrary docset fidelity are not established. Syntax colors are heuristic, not language-aware. Compare representative Dash and DevDocs pages before drawing conclusions about compatibility.
