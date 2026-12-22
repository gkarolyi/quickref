# Native QuickRef reader

The GPUI application lives in [`crates/quickref`](../crates/quickref). It reads sanitized HTML from [`quickref-core`](../crates/quickref-core), not the original untrusted page. The core rebuilds pages from allowlisted elements and attributes, embeds bounded local raster images, and strips scripts, arbitrary styles, and remote images. GPUI maps anchors (including legacy names) to native, virtualized blocks. Its rich text renderer handles common lists, tables, images, inline code, and selection within blocks. There is no webview or general HTML/CSS engine.

Explicit document links take precedence over inferred symbol links. Relative links stay in the installed version, including links to unindexed pages. Explicit absolute HTTP(S) links open in the system browser on click. Selection across blocks, nested table anchors, and fidelity for arbitrary HTML are not guaranteed.

Tree-sitter supports Rust, Go, Python, JavaScript/JSX, TypeScript/TSX, Bash, C, C++, Java, JSON, HTML, and CSS. For mixed-language examples, use `<pre><code class="language-bash">…</code></pre>` or `data-language`. Unlabelled examples use the docset name or ID. Unknown languages and blocks over 16 KiB use plain styling. The bundled Rust collections pack produces the `reader.png` and `mixed-languages.png` captures; no grammars or documentation are downloaded during tests.

## Reader controls

Click the docset name above the outline to browse installed versions. Select one with the mouse or ↑/↓ and Enter. Escape or a click outside dismisses the menu. Selecting even the current version opens its home page (`index.html` or `index.htm`); if neither renders, QuickRef builds an alphabetical index with 50 symbols per page. Back restores the prior reading position. This menu is separate from scoped search (Cmd/Ctrl+K) and global search (Cmd/Ctrl+L).

Drag the right edge of the outline to resize it. The highlighted row follows the top visible block, using document fragments rather than symbol names. QuickRef remembers the preferred width and the last page’s block and pixel offset. Changing the window width or font size can reflow the text within that block.

Use Ctrl/Cmd with minus and plus to change the reader size (12–24 px). Press Ctrl/Cmd+0 to reset to 16 px. Press `?` in the reader for keyboard shortcuts. Code actions move above the text in narrow layouts. Copy briefly changes to Copied without adding the language label to the clipboard.

Hover an outline symbol or a linked token in code or simple prose for a local excerpt. Previews do not open external links or change history. Complex rich HTML remains with the HTML renderer. The original examples in `fixtures/fidelity.quickref` exercise Go, Python, MDN, PostgreSQL and Rails markup through the offline importer.

## Offline verification

Run `mise run check` for core and simulated GPUI interaction tests. `mise run render` additionally writes `artifacts/gpui/` captures for the reader, picker, recents, anchors, history, Settings, onboarding, discovery, import, and Find. Opening the picker leaves the lower half of the document unchanged. Back restores the document and sidebar pixel for pixel, and closing Settings restores the earlier reader frame. The narrow `unified.png` layout reserves room for native controls but cannot verify AppKit. Pointer tests use GPUI debug selectors, not hard-coded positions or accessibility names.

## Search latency

Run `mise run bench:search` to measure warm SQLite lookup, ranking, and highlight range generation in a release build. The benchmark generates 100,000 symbols across four versions of a synthetic docset and reports 25 samples per query, with no timing assertions. It measures neither keystroke-to-paint latency nor document loading.

One ARM64 Linux run (p95 in ms):

| Scope | Browse | One character | Qualified exact | Fuzzy initials | Miss |
| --- | ---: | ---: | ---: | ---: | ---: |
| All 100,000 symbols | 0.03 | 15.68 | 17.12 | 11.60 | 9.45 |
| One 25,000-symbol version | 0.02 | 4.44 | 6.17 | 3.68 | 2.92 |

Indexed browsing reduced global empty-query p95 from 17.81 ms to 0.03 ms. Typed nonempty queries now scan the index on a background task using a read-only connection. Changing the query or closing the picker cancels delivery of old results. Enter during a lookup opens the selection when the latest results arrive.

`mise run bench:paint` generates 100,000 symbols across two docsets with two versions each and dispatches 30 edits. It measures through the first GPUI draw, then through a second draw after pending tasks settle. In a Linux headless debug run, first-paint p95 went from 173 ms to 5.8 ms; settled p95 was 175 ms before and 173 ms after. This measures responsiveness, not a faster index scan. It excludes OS presentation and is not comparable to the release-mode SQLite timings above.
