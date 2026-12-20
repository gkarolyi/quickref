# Planned work

- [x] **Fix reader rendering after opening a Dash/Zeal symbol.** Verified on Linux/WebKitGTK that deep anchors paint at the selected section without manual scrolling.
- [ ] **Verify the symbol-search spelling fix on macOS.** Symbol search now opts out of spelling correction and capitalization. With “Correct spelling automatically” enabled, type an API identifier, add a space, then leave the field and confirm the text stays unchanged.
- [ ] **Verify reader-size shortcuts on macOS.** Native shortcuts are wired up and verified with reader focus on Linux. On macOS, press `Cmd` + `+` and `Cmd` + `-` with focus in an imported page and confirm that only the document changes size.
- [x] **Show download and install progress.** QuickRef reports bytes when the server supplies a total and separates downloading, extracting, installing files, and indexing. A live Boost 1.88.0 install took about 210 seconds, with 197 seconds spent downloading; it completed without a timeout.
- [x] **Unify Installed Sources and Discover Docsets.** One Sources window lets users browse installed versions, switch to the catalog without losing their filter, and import local documentation. Verified both views on Linux/WebKitGTK.
- [x] **Support legacy Dash docset indexes.** Imports the four-table ZDash schema and separate anchors using the same validation as modern Dash indexes. An offline fixture verifies import, search, and exact reader navigation on Linux/WebKitGTK.
- [x] **Speed up large Dash downloads.** Use four validated byte ranges on compatible servers and fall back to a single stream otherwise. One packaged Boost 1.88.0 run spent about 26 seconds downloading, versus 197 seconds in the earlier run.
- [x] **Design a QuickRef app logo.** The open-book and magnifier artwork is used in the toolbar, favicon, and native icons. Verified in the packaged desktop app on Linux/WebKitGTK.
- [ ] **Verify the macOS GitHub release process end to end.** The universal DMG workflow and [release guide](docs/macos-release.md) are in place and the workflow passes `actionlint`. Run a manual build on GitHub, then configure the Apple signing/notarization secrets and verify a tagged draft release.
