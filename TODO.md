# Planned work

- [x] **Fix reader rendering after opening a Dash/Zeal symbol.** Verified on Linux/WebKitGTK that deep anchors paint at the selected section without manual scrolling.
- [x] **Verify the symbol-search spelling fix on macOS.** Confirmed on a Mac with “Correct spelling automatically” enabled.
- [x] **Verify reader-size shortcuts on macOS.** Confirmed that ⌘+ and ⌘− resize only the document when an imported page has focus.
- [x] **Show download and install progress.** QuickRef reports bytes when the server supplies a total and separates downloading, extracting, installing files, and indexing. A live Boost 1.88.0 install took about 210 seconds, with 197 seconds spent downloading; it completed without a timeout.
- [x] **Unify docset management in Settings.** Browse installed versions in a table, switch to Discover without losing the filter, or import local documentation in the same window.
- [x] **Support legacy Dash docset indexes.** Imports the four-table ZDash schema and separate anchors using the same validation as modern Dash indexes. An offline fixture verifies import, search, and exact reader navigation on Linux/WebKitGTK.
- [x] **Speed up large Dash downloads.** Use four validated byte ranges on compatible servers and fall back to a single stream otherwise. One packaged Boost 1.88.0 run spent about 26 seconds downloading, versus 197 seconds in the earlier run.
- [x] **Design a QuickRef app logo.** The open-book and magnifier artwork is used in the toolbar, favicon, and native icons. Verified in the packaged desktop app on Linux/WebKitGTK.
- [x] **Provide a local install without Apple Developer credentials.** `mise run install` builds and installs for the current user on macOS and Linux. The GitHub DMG is an optional test artifact, not a notarized release.
- [x] **Evaluate Rune as an alternative desktop frontend.** [Keep Tauri for now](docs/rune-evaluation.md); revisit only once there is a credible cross-platform path for the imported HTML reader.
- [ ] fix spelling correction in other input boxes
- [ ] browse symbols on the docset management page is useless, need to be able to remove or update docsets too
- [ ] need a quick navigation option inside a package or language, like a symbol picker inside the current docset
- [ ] adding MCP server feature
- [ ] easier one command install process from public registry, homebrew/apt/cargo for example
- [ ] UX review + native UI evaluation
