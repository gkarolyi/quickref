# URL import: offline evaluation

**Recommendation, not an implementation:** add a static-site importer alongside Dash, DevDocs and local packs. Start with searchable guides, not a promise of API-index parity. Prototype a compiler from a bounded snapshot to a temporary [v1 pack](packs.md), using the existing native reader. Keep the URL/anchor map independent of the output format. Don't ship a second rendering engine, persist two document formats or make a converter part of the app yet.

The deciding result was not speed. Both paths retained every link URL, but five of 18 links lost their destination in the default structured tree. Even the current reader only gets one of the links to the enclosing table. And neither representation tells us how to name and type all the symbols.

## Reproduce

From the repository root, after dependency setup (`mise exec -- cargo fetch --locked --manifest-path experiments/site-import/Cargo.toml` if needed):

```sh
mise exec -- cargo build --frozen --release --manifest-path experiments/site-import/Cargo.toml --target-dir target
target/release/site-import-probe | python3 experiments/site-import/score.py
for mode in native tree native tree native tree; do target/release/site-import-probe "$mode"; done
```

The [isolated probe](../experiments/site-import/src/main.rs) builds a disposable pack and imports it into a temporary library. It uses both Rust pages, the Orbit rotation guide and PNG, both fidelity pages, legacy Dash compass HTML and an [original component page](../experiments/site-import/components.html). Only the last needs chrome extraction (`main`). No website requests, desktop, JS or user library. Run without arguments to inspect paired JSON lines.

Both paths receive the **same `Library::document` output**, including core allowlisting and image embedding. A calls the actual `document::parse_indexed` from the desktop. B calls `html-to-markdown-rs` 4.1.0 `convert` with `include_document_structure: true`, otherwise defaults; inspect `DocumentStructure`, not reparsed Markdown. This tests the data available to a renderer, not GPUI pixels, click dispatch, a visitor-assisted mapping or a second native renderer. A converter operating before sanitation might see more attributes, but would need its own safe output boundary.

## Findings

| Seven pages | A: native blocks | B: structured tree |
| --- | ---: | ---: |
| Original heading IDs with matching text | 38/38 | 38/38 |
| Other source destinations mapped | 6/6 (2 coarse) | 0/6 |
| Local hrefs retained in block HTML / annotations | 18/18 | 18/18 |
| Target coverage by link occurrence | 17 intended blocks, 1 coarse | 13 intended nodes, 5 missing |
| Code samples, identical text in order | 25 | 25 |
| Explicit language hints | 5/5 | 0/5 |
| Representation bytes (sanitized HTML vs compact JSON of tree alone) | 11,675 | 38,861 |
| Warm median / p95 per corpus, µs | 207–211 / 221–236 | 370–372 / 426–444 |
| Linux process peak after large input, KiB | 23,372–23,848 | 27,192–28,516 |

- **Destinations:** the [scorer](../experiments/site-import/score.py) joins by page and source fragment, not generated IDs. Manual inspection of the six extra mappings: `Clone` on a section lands on its first heading, `dict.get` on the definition term, `base` and `//apple_ref/func/trueNorth` on the intended headings. `inline` and `row` only reach their paragraph and table. Five missing tree links are to `Clone`, `base`, `dict.get` twice and `row`. A URL in an annotation is not proof of offline navigation.
- **Structure:** B gives useful heading groups, byte-range links and a table grid including the two-column header and linked cell. It keeps the styled signature together where A splits code and return type. But the definition becomes two paragraphs. A retains `dt`/`dd` and table markup. Both retain the warning, method list, inactive example and indented shell code. Both lose button labels **upstream** in sanitation. Normalize components before that step. Both carry one local PNG data URL and no remote source (alt text remains). This is not a measured asset download success rate.
- **Search:** using only literal heading text at its own source ID matched **30/30 Rust, 3/3 Orbit, 0/5 fidelity** curated names at the same target. The latter mix prefixed headings, wrappers, a definition and a legacy name. `dict.get` is searchable in the supplied index even though it isn't a heading. This is exact name/target agreement, not fuzzy recall, type inference or a publisher inventory comparison. The small authored Rust fixture especially favors headings.
- **Cost:** ARM64 Linux, Rust 1.100.1 release, three fresh processes per mode, 20 warmups then 101 timed passes per process, one page at a time. Includes parsing, output construction and drop (B also produces Markdown); excludes shared pack setup, sanitation, serialization, network, indexing and paint. Stress only: repeat sanitized `map.html` 200 times (1,134,000 bytes, duplicate IDs); `/proc/self/status` VmHWM before stress was 8,324–9,160 / 9,892–10,656 KiB respectively. High-water marks include setup and allocator effects, not isolated live tree sizes. Bytes compare uncompressed interchange candidates including embedded image, not installed disk use. The ~3.3× JSON size isn't intrinsic to all tree encodings. Neither these timings nor the memory stress predict whole-site import latency or time to first paint.

## Proposed boundaries

1. **Plan a snapshot.** Confirm public HTTPS origin, segment-bounded path root, version and locale, not the entire domain by default. Discover links from navigation *before* stripping it. Optionally merge scoped sitemap entries and publisher indexes; neither overrides policy. Use a deterministic queue, strip fragments for fetch only, preserve trailing slash semantics, reject unapproved query variants, cap depth and deduplicate cycles. Treat canonical tags as hints, not authorization or proof that versions are identical. Record redirect aliases and final URLs. A single sidebar may be incomplete; report counts and exclusions.
2. **Separate network policy from parsing.** Start with a replayable fetch interface. For live use don't call [`http::get`](../crates/quickref-core/src/http.rs) unchanged: its bounded transfer is useful but it doesn't enforce crawl scope per hop. Disable automatic redirects; validate seed, every hop, robots, sitemap, inventory and asset request. Reject credentials, nonstandard ports, ambiguous encoded separators/traversal, private, loopback, link-local, reserved and mapped non-public addresses. Validate DNS answers and bind connections to approved addresses with hostname TLS verification; no unchecked re-resolution or proxy bypass. No cookies or ambient auth. Respect permissions, robots and Retry-After, identify the client, start serially with per-host pacing. Bound retries, deadlines, redirects, pages, pending URLs, decoded bytes per response and total, file count, disk and memory. Cancel cleanly; fail closed if policy can't be enforced.
3. **Extract without losing destinations.** Spool bounded responses to private staging, process one DOM at a time with the existing `scraper` stack first. Record title, hierarchy, all IDs and legacy names with owning elements. Prefer tested generator selectors, then `main`/`article`, then reviewed body fallback. Remove repeated chrome, not dense API indexes. Expand static tabs with labels, retain warnings, signatures and code whitespace. Flag empty shells, login/error pages, missing panels and suspicious repeated content; decline JS-only sites rather than execute scripts. Generic prose extraction needs a separate recall test, not a default. Prefer publisher static exports to headless browsing.
4. **Link in a second pass.** Resolve references against final response URL and validated HTML base, then apply policy. Assign collision-checked portable `.html` names (`index.html` for home), never filesystem paths derived directly from URLs. Map aliases to the completed snapshot; rewrite to relative paths with once-encoded case-sensitive fragments. [`DocumentLink`](../crates/quickref-core/src/links.rs) rejects local queries and treats absolute HTTP(S) links as external. Keep allowed external links explicit and click-only; mark missing internal targets unavailable with diagnostics, not silent page-top or online fallback. Validate against sanitized visible blocks, not just [`format::index`](../crates/quickref-core/src/format.rs), which checks files and fragment syntax, not landings. Detect duplicates, empty trailing anchors and dropped wrappers. Report exact, approximate and unresolved separately; don't advertise coarse targets as precise symbols. For required row/inline precision, preserve a finer position or explicitly decline that target.
5. **Localize assets, not websites' runtimes.** Select one bounded raster candidate from `src`/`srcset`, same origin and approved asset roots only initially. Deduplicate by content, check detected format, decoded dimensions and frames, write local relative paths without query or fragment. Preserve alt text and count omissions. No CSS dependencies, scripts, SVG or remote fetch at read time. Respect [`render.rs`](../crates/quickref-core/src/render.rs) limits (128 attempts, 1 MiB each, 2 MiB combined per page). Keep files separate; its data URLs are read-time output, not reusable pack input. Share allowlist rules for safe staging and retain read-time sanitation.
6. **Index independently.** Emit page and heading entries in reading order with stable collision-free anchors for unanchored headings. Use parent context for duplicates, not invented API kinds. Compare a bounded, non-executable Sphinx inventory against generated entries for the same version before adding framework adapters or alias expansion. Resolve all entries through the same map. Existing SQLite search is symbol-based; evaluate body full-text search separately from the picker and its memory budget.
7. **Publish immutable versions.** Derive a stable site ID from approved project identity and locale, not `latest` or a release-specific path alone. Record requested and final roots, version evidence, capture time, recipe revision, content digests and omissions in a prototype report. Require confirmation for inferred releases; label moving sources as snapshots with a digest suffix. Reject cross-version leakage and mixed revisions; no automatic refresh. Reuse [`Library::import`](../crates/quickref-core/src/store.rs) copy and transaction, with space for staging plus installed copy. Same slug/version conflicts, so skip identical snapshots and offer a distinct revision for changed content. Don't assume arbitrary sidecars survive pack import. Re-resolve source URLs and fragments on update, never block ordinals.

## Implementation order and gates

1. **Offline compiler first.** Replay a small URL graph with redirects, base URLs, query collisions, missing assets, multiple versions, a dynamic shell and malicious markup. Emit a temporary pack and report. Import, remove staging, search, open and follow links offline; assert intended landing text and zero unreported losses. Share the reader's destination logic rather than maintaining a second approximation. Keep Dash/DevDocs regression tests unchanged.
2. **Bounded live pilot.** Only after fake resolver/transport tests cover rebinding, redirect escapes, decompression limits, cancellation and rollback, expose opt-in URL preview and import. Show scope, estimated size, version, skipped pages and incomplete links before publication. Measure network wait separately from extraction, installation, first readable page, peak RSS and disk on permitted larger snapshots. No network in automated tests.
3. **Improve coverage based on failures.** Test generator rules and publisher inventories against version-matched gold targets and typed aliases. Measure precision and recall, including link-heavy pages. Revisit a visitor-backed tree only if it preserves non-heading positions and materially improves rendering enough to justify another adapter and migration path. Decide on durable provenance storage, full-text search and any isolated dynamic capture separately.

## Follow-up: implemented importer warning audit

The six saved live reports predate the fixes below. Counts are occurrences, not unique URLs across imports. Each affected page produces one unresolved-link warning, even for hundreds of links.

| Snapshot | Pages with link warnings | Unresolved links | Other warnings |
| --- | ---: | ---: | --- |
| Rails API | 100 shown | 181 shown | 3 additional warnings beyond the report cap, causes unknown |
| Actual Budget | 4 | 10 | 1 page without readable static text (`actual-server-repo-move`) |
| Rails Guides | 11 | 20 | 1 unsafe/out-of-scope URL, 1 external GIF |
| Go std | 33 | 509 | 3 SVG icons |
| Go net/http | 1 | 12 | 3 SVG icons |
| Cobra | 1 | 2 | 4 SVG icons, 1 SVG badge, 5 external images |

The original summaries lack destination URLs. In particular, `simd/archsimd` (300) and `go/ast` (58) account for most Go std misses, but counts alone cannot identify their causes. New reports separate missing fragments on installed pages from unavailable targets. Rails API follows the publisher inventory, not arbitrary source listings. The reports do not establish how many links pointed to unpublished files.

### Before and after on cached HTML

- **Go net/http: 12 → 0 unresolved same-page links.** Deprecated `CloseNotifier`, `ProtocolError` and `Transport.CancelRequest` headings were inside disclosure summaries. Preserving their heading blocks also restores declaration search. The baseline extractor already skipped shared icons in this capture; don't attribute the historical icon warnings to the heading fix.
- **Actual `/docs/install/`: 6 → 3 unresolved same-page links.** Three references now reach two individually numbered footnotes. Three return links still point to inline positions, two inside table cells. Landing at the enclosing block would be misleading.

These were extraction replays, not new full-site measurements. Reproduce the reduced installation, search and navigation cases with `mise exec -- cargo test --frozen -p quickref-core --lib website::tests` (no network or cached pages required).

### Live follow-up with destination diagnostics

All six imports succeeded in fresh profiles. These runs took place during development, with the Go field fix for std, the layout-table fix for Rails API and the static redirect fix for Actual. They predate the final image candidate preference, constant assignment formatting and `#sidebar` heading fix. Compare as live observations, not a controlled replay of identical publisher bytes.

| Snapshot | Pages / assets | Symbols before → after | Unresolved before → after | Missing fragments / unavailable targets after |
| --- | ---: | ---: | ---: | ---: |
| Rails API | 1,384 / 0 | 10,007 → 10,017 | ≥181 → 153 | 34 / 119 |
| Actual Budget | 126 / 373 | 1,639 → 1,639 | 10 → 5 | 5 / 0 |
| Rails Guides | 76 / 18 | 3,703 → 3,703 | 20 → 20 | 8 / 12 |
| Go std | 186 / 0 | 18,534 → 19,003 | 509 → 327 | 11 / 316 |
| Go net/http | 1 / 0 | 422 → 425 | 12 → 0 | 0 / 0 |
| Cobra | 2 / 0 | 285 → 287 | 2 → 0 | 0 / 0 |

- Go std: `simd/archsimd`, `go/ast` and `net/http/httputil` now report 0, 0 and 2 misses. The original logs don't identify all lost targets. The new sample includes excluded `internal` subtrees, commands outside the standard library inventory and platform-specific syscall fragments. Package-only `net/http` has a different scope: dependencies are external, not promised offline.
- Rails API: `ActiveRecord::Type` and `ConnectionPool` went from nine misses each to zero. `FixtureSet` still reports 15 unavailable targets. Publisher `/files/` paths account for 69 sampled source/destination pairs across the API. Rails Guides still references older versions. Don't alias those to the current release.
- Actual: `actual-server-repo-move` is an empty zero-delay refresh stub with a matching canonical. The importer maps it to the already installed install guide without following a script or enqueuing a new URL. Four misses are inline footnote returns. The fifth, `/docs/settings/#sidebar`, was a real heading mistaken for chrome; a subsequent replay verified the restored heading, symbol and anchor.
- Cobra still excludes five external images and one SVG badge. Guides still excludes an external GIF and an unsafe or out-of-scope page. The historical Go icon warnings did not recur. The raster fallback fixture checks that a local alternative is embedded without downloading an external primary or an extra resolution.

Headless reader spot checks landed on `ast.File.Comments`, `http.ProtocolError` and the `Active Model BigInteger Type` heading inside `ActiveRecord::Type`. This checks the rendered blocks, not OS integration or every link.
