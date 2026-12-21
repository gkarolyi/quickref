# QuickRef screenshots

| Feature | Highlights |
| --- | --- |
| Reader | [Bundled sample](reader-sample-library.png), [expanded example](reader-sample-expanded-example.png), [Dash deep anchor](reader-dash-symbol-anchor.png), [legacy docset](reader-legacy-dash-docset.png), [hidden outline](reader-outline-hidden.png), [larger text](reader-text-size-enlarged.png) |
| Search | [Source suggestion](search-source-suggestion.png), [scoped search](search-docset-scope.png), [qualified symbol](search-qualified-symbol.png), [no results](search-no-results.png) |
| Settings → Installed | [Empty library](settings-installed-empty.png), [installed versions and symbol browser](settings-installed-docsets.png), [symbol pagination](settings-installed-symbol-pagination.png) |
| Settings → Discover | [DevDocs catalog](settings-discover-catalog.png), [Dash / Zeal catalog](settings-discover-dash-catalog.png), [version selection](settings-discover-version-details.png), [download progress](settings-install-download-progress.png), [installation success](settings-install-success.png) |
| Settings → Import | [Local docset form](settings-import-local-docset.png), [import error](settings-import-error.png) |
| Raycast and Quicklinks | [All sources](quicklink-search-all-docsets.png), [one source](quicklink-search-one-docset.png), [exact result opened in QuickRef](raycast-open-exact-symbol.png) |
| macOS | [Unified toolbar](macos-unified-toolbar.png), [Settings via ⌘+,](macos-settings-keyboard-shortcut.png), [scoped Quicklink](macos-quicklink-scoped-search.png) |

Most images come from the packaged Linux Tauri app using offline fixtures. The install stages and catalog loading/error/empty states use the real Svelte UI with controlled responses in Bun WebView, so those states can be captured without downloading docsets. The Raycast result image shows the destination in QuickRef, not the Raycast app. macOS images come from [packaged macOS CI](https://github.com/gkarolyi/quickref/actions/runs/50605050282); the QuickRef UI and runtime used for those images are unchanged.

To capture fresh Linux images from the project root:

```sh
out=$(mktemp -d)
QUICKREF_SCREENSHOT_DIR="$out" mise run check
QUICKREF_SCREENSHOT_DIR="$out" QUICKREF_SCREENSHOT="$out/quickref.png" mise run smoke:packaged
```

The output directory contains the extra gallery captures and the standard smoke screenshots (which retain their `quickref-*` names). The `macos-*` images are captured separately by macOS CI.
