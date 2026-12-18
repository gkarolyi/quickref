# Planned work

- [x] **Fix reader rendering after opening a Dash/Zeal symbol.** Verified on Linux/WebKitGTK that deep anchors paint at the selected section without manual scrolling.
- [ ] **Verify the symbol-search spelling fix on macOS.** Symbol search now opts out of spelling correction and capitalization. With “Correct spelling automatically” enabled, type an API identifier, add a space, then leave the field and confirm the text stays unchanged.
- [ ] **Verify reader-size shortcuts on macOS.** Native shortcuts are wired up and verified with reader focus on Linux. On macOS, press `Cmd` + `+` and `Cmd` + `-` with focus in an imported page and confirm that only the document changes size.
- [x] **Show download and install progress.** QuickRef reports bytes when the server supplies a total and separates downloading, extracting, installing files, and indexing. A live Boost 1.88.0 install took about 210 seconds, with 197 seconds spent downloading; it completed without a timeout.
- [x] **Unify Installed Sources and Discover Docsets.** One Sources window lets users browse installed versions, switch to the catalog without losing their filter, and import local documentation. Verified both views on Linux/WebKitGTK.
- [ ] **Investigate legacy Dash docset support.** Identify older `docSet.dsidx` schemas that lack the standard `searchIndex` table, and determine how to import their symbols and anchors safely. Add an offline fixture for any supported legacy schema.
