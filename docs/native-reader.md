# Native QuickRef reader

The GPUI application lives in [`crates/quickref`](../crates/quickref). It reads sanitized HTML from [`quickref-core`](../crates/quickref-core), not the original untrusted page. The core rebuilds pages from allowlisted elements and attributes, embeds bounded local raster images, and strips scripts, arbitrary styles, and remote images. GPUI maps anchors (including legacy names) to native, virtualized blocks. Its rich text renderer handles common lists, tables, images, inline code, and selection within blocks. There is no webview or general HTML/CSS engine.

Explicit document links take precedence over inferred symbol links. Relative links stay in the installed version, including links to unindexed pages. Explicit absolute HTTP(S) links open in the system browser on click. Selection across blocks, nested table anchors, and fidelity for arbitrary HTML are not guaranteed.

The reader and quick previews share offline Tree-sitter highlighting for Rust, Go, Python, Ruby/Rails, JavaScript/JSX, TypeScript/TSX, C, C++, C#, Java, PHP, Kotlin, Swift, SQL, Bash, JSON, HTML, CSS, YAML, TOML, XML, and Markdown.

For mixed-language examples, use `<pre><code class="language-bash">…</code></pre>` or `data-language`. Unlabelled examples use the docset name or ID. Unknown languages and blocks over 16 KiB use plain styling. The bundled Rust collections pack produces the `reader.png`, `quick-preview.png`, and `mixed-languages.png` captures; no grammars or documentation are downloaded during tests.

## Reader controls

Click the docset name above the outline to browse installed versions. Select one with the mouse or ↑/↓ and Enter. Escape or a click outside dismisses the menu. Selecting even the current version opens its home page (`index.html` or `index.htm`); if neither renders, QuickRef builds an alphabetical index with 50 symbols per page. Back restores the prior reading position. This menu is separate from scoped search (Cmd/Ctrl+K) and global search (Cmd/Ctrl+L).

Drag the right edge of the outline to resize it. The highlighted row follows the top visible block, using document fragments rather than symbol names. QuickRef remembers the preferred width and the last page’s block and pixel offset. Changing the window width or font size can reflow the text within that block.

Use Ctrl/Cmd with minus and plus to change the reader size (12–24 px). Press Ctrl/Cmd+0 to reset to 16 px. Press `?` in the reader for keyboard shortcuts. Code actions move above the text in narrow layouts. Copy briefly changes to Copied without adding the language label to the clipboard.

In **Settings → Appearance**, choose the reader’s **Text font** and **Code font** independently. Search by family name, then click a match or press Enter to select the first result. Clear the search to find the default at the top. To use your own font, install it in your operating system first and restart QuickRef if it doesn’t appear. Choices are saved in your QuickRef profile; unavailable fonts fall back to the bundled defaults.

The defaults are [Source Sans 3 (3.052)](https://github.com/adobe-fonts/source-sans/releases/tag/3.052R) for prose and [Fira Code (6.2)](https://github.com/tonsky/FiraCode/releases/tag/6.2) for code. Both are distributed under the SIL Open Font License 1.1. The original notices are in [`assets/fonts/`](../assets/fonts/) and are available from `quickref --font-licenses` (or `QuickRef.app/Contents/MacOS/quickref --font-licenses` from the app bundle).

Hover an outline symbol or a linked token in code or simple prose for a local excerpt. Previews do not open external links or change history. Complex rich HTML remains with the HTML renderer. The original examples in `fixtures/fidelity.quickref` exercise Go, Python, MDN, PostgreSQL and Rails markup through the offline importer.

### Books and mathematics

For [packs with navigation](packs.md#optional-book-contents), **Contents** shows the publisher’s reading order. Expand a branch with its arrow, open a destination with its title, or click a group title to toggle it. The current document’s additional anchored symbols appear under their sections. **Symbols** lists just the current page’s index; it is also available without a publisher tree. QuickRef remembers the mode and manual disclosures per installation. The sidebar starts at 320 px; drag its right edge to resize it.

Press **F6** or click the filter. Matches retain their ancestors without changing your expanded branches. Enter opens the first match; ↓ moves focus to the tree. Use ↑/↓, Home/End, ← to collapse or move to the parent, → to expand or move to the first child, and Enter to open. Escape clears the filter and returns focus to the reader. Scrolling follows the article without reopening manually collapsed branches. Use **Reveal current** to reopen the active path or **Collapse all** for an overview.

Click a figure panel to enlarge it, a question to reveal its answer, or scroll horizontally inside a wide table. A link into a grouped figure lands on that group.

Pandoc `span.math.inline` and `span.math.display` carry TeX as text. The reader typesets supported formulas locally with Mathra and rasterizes only its generated output. Simple expressions, unsupported commands and expressions over the rendering budget use a text representation. Find and CLI output use text rather than image pixels. This does not execute the site’s MathJax, download fonts, enable arbitrary SVG or implement a complete TeX environment.

## Offline verification

Run `mise run check` for core and simulated GPUI interaction tests. `mise run render` additionally writes `artifacts/gpui/` captures for the reader, picker, recents, anchors, history, Settings, onboarding, discovery, import, and Find. Opening the picker leaves the lower half of the document unchanged. Back restores the document and sidebar pixel for pixel, and closing Settings restores the earlier reader frame. The narrow `unified.png` layout reserves room for native controls but cannot verify AppKit. Pointer tests use GPUI debug selectors, not hard-coded positions or accessibility names.

To check a real book separately, use a dedicated `QUICKREF_HOME` with an already installed snapshot (these commands update history). Set `QUICKREF_BOOK_SYMBOL` to a numeric ID from `quickref-cli search`, without `installed-`. For Vertex use the chapter “4. The Degree of a Vertex”. The first test follows every contents entry and returns; the second captures the actual reader after clicking the question above Figure 4.1. Neither test downloads anything.

```bash
mise exec -- cargo test --frozen -p quickref --features ui-tests --lib check_installed_book_destinations -- --ignored --nocapture
unset DISPLAY WAYLAND_DISPLAY
export QUICKREF_CAPTURES="book-chapter|$QUICKREF_BOOK_SYMBOL
book-figure|$QUICKREF_BOOK_SYMBOL|Three hypercube|-1|0|open
book-filter|$QUICKREF_BOOK_SYMBOL|||||platonic"
mise exec -- cargo test --frozen -p quickref --features ui-tests --bin quickref capture_book -- --ignored --nocapture
```

Each line in `QUICKREF_CAPTURES` is `filename stem|symbol ID or exact name|text landmark|block offset|pixel inset|open|sidebar filter`. Trailing fields are optional. Captures go to `artifacts/gpui/`.

## Search latency

Run `mise run bench:search` to measure warm SQLite lookup, ranking, and highlight range generation in a release build. The benchmark generates 100,000 symbols across four versions of a synthetic docset and reports 25 samples per query, with no timing assertions. It measures neither keystroke-to-paint latency nor document loading.

ARM64 Linux release-mode p95 in ms, before → after separating eligibility from scoring:

| Scope | Browse | One character | Qualified exact | Fuzzy initials | Miss |
| --- | ---: | ---: | ---: | ---: | ---: |
| All 100,000 symbols | 0.03 → 0.03 | 15.43 → 11.69 | 17.58 → 6.00 | 11.44 → 6.46 | 9.55 → 5.53 |
| One 25,000-symbol version | 0.03 → 0.03 | 4.07 → 3.35 | 5.63 → 1.16 | 3.62 → 1.38 | 2.68 → 1.16 |

Empty queries still browse in index order. SQLite previously evaluated the full rank to filter candidates and again to sort matches. Every match must contain the folded query as a subsequence, and the lowest ranking tier accepts any such subsequence. The SQLite path now checks just that condition (using `instr` for one character), scores survivors once, and generates highlights only for displayed hits. Global typed searches on this path scan the symbols table sequentially. `bench:search` measures this path, not the desktop cache.

The desktop runs typed searches on a background task with a read-only connection. Changing the query or closing the picker cancels delivery of old results. Enter during a lookup opens the selection when the latest results arrive.

`mise run bench:paint` generates 100,000 symbols across two docsets with two versions each and dispatches 30 edits. It measures through the first GPUI draw, then through a second draw after pending tasks settle. In headless Linux **debug** runs, settled p95 was **176.40 → 129.35 → 55.23 ms** (original → optimized SQLite → desktop cache); first-paint p95 was **5.38 → 5.64 → 5.68 ms**. These timings exclude OS presentation and are not comparable to release timings.

### Million-symbol desktop benchmark

`mise run bench:scale` runs headless GPUI in **release** mode. A separate process imports four synthetic versions of 250,000 distinct names each, keeping import allocations out of the reader's memory measurements. The benchmark types `hmgkv` and backspaces to empty five times, settling each edit. It then submits each independent query 20 times from empty, measuring query change through settled draw without keystroke dispatch. No timing assertions or OS presentation are involved.

The following historical ARM64 Linux comparison measures the optimized SQLite path (`af599e2`) and lazy cache (`9a92971`), in ms. Only the lazy version includes cache construction in the first `h`. See below for the current startup warm-up.

| Measurement | SQLite p50 | SQLite p95 | Cached p50 | Cached p95 |
| --- | ---: | ---: | ---: | ---: |
| Typing, first draw | 0.22 | 0.94 | 0.20 | 0.92 |
| Typing, settled draw | 73.79 | 124.30 | 7.91 | 18.28 |
| `g` | 120.88 | 126.19 | 14.94 | 15.68 |
| `module42::HashMap::get_mut` | 65.13 | 71.63 | 4.23 | 4.64 |
| `hmgkv` | 68.61 | 75.81 | 4.77 | 5.25 |
| `not_a_symbol` | 57.44 | 60.31 | 0.19 | 0.20 |

| Cost | SQLite | Cached |
| --- | ---: | ---: |
| First `h` through settled draw (single observation) | 132.86 ms | 208.61 ms |
| Reader RSS before searching | 209.70 MiB | 206.45 MiB |
| Reader RSS after first lookup | 211.90 MiB | 256.96 MiB |
| Final RSS / peak RSS | 212.45 / 212.45 MiB | 257.04 / 257.04 MiB |
| RSS growth during searches | 2.75 MiB | 50.59 MiB |
| `library.sqlite3` before and after | 196.38 MiB | 196.38 MiB |

Linux `/proc/self/status` reports whole-process RSS and high-water mark, including the renderer. Comparing growth from each run's own starting point suggests about **48 MiB extra resident memory**. The index is not written to disk. Two repeat runs measured 18.61 and 18.64 ms settled typing p95, but 251.84 and 191.37 ms for the first lookup. A prototype retaining both original and lowercase names used 86.77 MiB of RSS growth for 15.44 ms settled p95; the shipped version stores names once and folds candidates on demand.

### Background warm-up

The desktop schedules a background build after the first draw and on library refresh. Builders take turns and skip unchanged installations. Each build checks the installed folders again in a fresh SQLite snapshot before publishing; a concurrent replacement discards the obsolete build. Searches never wait for the cache lock: if it is busy or the snapshot is stale, they use a read-only SQLite lookup. A stale lookup also requests a refresh, including for a CLI reinstall under the same slug and version.

`bench:scale` starts its startup timer just before refreshing the seeded session, including picker setup and headless renderer initialization but not process launch or import. It reports first draw separately, drains scheduled work and checks that the index is ready **before** the first keystroke. Here is one lazy baseline and the range of three background runs on ARM64 Linux:

| Measurement | Lazy | Background |
| --- | ---: | ---: |
| Startup through first draw | 148.12 ms | 56.37–210.16 ms |
| Startup through index-ready idle | Not built at idle | 229.64–396.07 ms |
| First draw to index-ready idle | — | 173.26–185.91 ms |
| First `h` after idle through settled draw | 189.98 ms | 17.61–19.68 ms |
| Typing first draw p95 | 0.89 ms | 0.91–0.95 ms |
| Typing settled p95 | 18.11 ms | 18.27–18.44 ms |
| RSS growth from first draw to idle | 0 MiB | 50.00–50.73 MiB |
| RSS growth from first draw to end of searches | 50.62 MiB | 50.09–50.77 MiB |
| SQLite size | 196.38 MiB | 196.38 MiB |

First-draw variability precludes inferring a startup speed change. The trade-off is about 50 MiB of resident memory and a background scan even if no search occurs. Since the simulated executor runs synchronous jobs serially, a separate two-thread probe after the searches drops the cache and starts an `h` lookup alongside a rebuild. SQLite returned in 133.46–137.91 ms while construction took 177.59–183.53 ms. This probe excludes GPUI draws; its extra allocations are reported separately.

Each block of 64 symbols has 26 ASCII letter bitmaps. Intersecting those maps rejects impossible candidates; other characters are checked by the normal Unicode matcher. Extending the folded query can narrow the previous complete set of matches, not just the displayed 40. A bounded heap reranks survivors using the same tie breakers as SQLite. Broad queries can still require linear work.

The reader keeps the index across picker openings. The main allocations are limited to 2,097,152 entries, 64 MiB of name text and about 6.75 MiB of bitmaps including the previous matches. Larger libraries fall back to SQLite rather than returning a partial result. Exceeding the text limit can incur a partial build before fallback; the reader remembers that decision for the current installations. Scoped searches, source directives, browsing and CLI queries continue to use SQLite.
