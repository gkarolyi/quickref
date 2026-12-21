# Website-first documentation import for QuickRef

**Status: research for a design decision, not an agreed direction.** This is a review of published APIs, selected source files and live website markup. No converters were run or benchmarked. In particular, a library having a suitable output type does not prove it produces good documents from real sites.

## Decision to make

Should QuickRef primarily consume existing Dash/Zeal and DevDocs packages, or should a user be able to paste a documentation URL and build a searchable offline library directly from upstream?

The working recommendation is **website-first, with existing packages as optional import sources**. Don't remove working importers to explore this. Instead, find out whether a website import can deliver the things users value about a curated docset: complete pages, useful search entries, precise destinations, offline links and the right version.

Three decisions can be made independently:

1. **Source:** where do the pages and search entries come from?
2. **Storage:** do we keep cleaned HTML, a semantic document tree, or both?
3. **Reader:** what can GPUI render well, and where would an isolated WebKit reader be worth its cost?

Choosing websites doesn't require abandoning HTML. Choosing native rendering doesn't require abandoning Dash.

## What existing docsets buy us

Much of the underlying documentation is published as HTML. The harder part to replace is the work someone did to turn it into a library.

| Concern | Existing packages | Direct website import |
| --- | --- | --- |
| Search | Dash can supply names, types and destinations independently of page markup. | Titles and headings are a useful baseline. Symbol types, aliases and namespaces may require an upstream inventory or generator-specific rules. |
| Offline completeness | A package can include assets and a known set of pages in one download. | Discover pages, resolve redirects, fetch assets, rewrite links and report omissions. |
| Versions | An archive may be the only accessible copy of older or private docs. | Can follow the publisher directly, but a moving `latest` URL isn't a reproducible version. |
| Coverage | Someone has to publish or build the package. | Much wider potential coverage, subject to access, crawl rules, dynamic content and site changes. |
| Maintenance | Handle package conventions and externally supplied indexes. | Maintain extraction rules and detect when a site redesign silently breaks them. |

[Dash's docset guide](https://kapeli.com/docsets) describes its search index. [DevDocs' contributor guide](https://github.com/freeCodeCamp/devdocs/blob/main/docs/adding-docs.md) makes a particularly useful distinction: `CleanHtml` normalizes content; `Entries` determines searchable names, types and paths. Keep those responsibilities separate even if we adopt none of its Ruby code.

A future catalog could list **source recipes** (start URL, permitted paths, version, content selector, optional indexing hints) alongside prebuilt archives. A user shouldn't need a recipe for a well-structured site.

## Anchors are not a Dash-only problem

The difference is **who defines the destination**.

- **QuickRef-generated search entries:** create the entry and its target from the same converted node. Searching a heading need not involve an HTML fragment at all.
- **Existing package indexes:** a supplied path and fragment must still land on the intended content, even if there's no visible heading there.
- **Website links and upstream symbol inventories:** these also supply external destinations. An imported guide linking to `api/reference#getbudgetmonths` imposes the same requirement as a Dash entry. Dropping Dash does not make this go away.

At import, record original page URLs, aliases, `id` attributes and legacy anchor names **before** transformations discard them. Carry their association with the content through conversion, then resolve links against the completed set of pages. Keep a mapping from source URL plus fragment to a document and a node, with a finer position where necessary. Don't assume a converter's generated node ID is the original HTML ID.

Capturing IDs alone isn't sufficient. An empty anchor can refer to the next visible block; a wrapper can contain multiple blocks; a table row or inline span may need a destination *inside* a block. Distinguish exact, approximate and unresolved targets. A link that silently opens the top of a long page is a bad result. Block ordinals are fine within a snapshot, not durable identities across updates.

The [current GPUI parser](src/document.rs) maps a requested fragment to a visible block in sanitized HTML. The [reader](src/article.rs) mixes native typography with GPUI Base TextView for rich HTML blocks. The [experiment README](README.md) notes that the core strips link destinations and non-local image sources. A website importer needs to resolve those references **before that information is lost**, without passing untrusted URLs or scripts through to the reader.

## Worked example: Actual Budget

Observed directly in the published HTML, not through a trial import:

- [Introduction](https://actualbudget.org/docs/): Docusaurus 3.10.2. The initial response contains article content; the inspected pages don't need JavaScript just to retrieve the text.
- [Sitemap](https://actualbudget.org/sitemap.xml): 126 URLs under `/docs/` at inspection time. The sitemap also lists unrelated pages. The [root llms.txt](https://actualbudget.org/llms.txt) returned a not-found page.
- [API reference](https://actualbudget.org/docs/api/reference): `.theme-doc-markdown` is more precise than `article`, which also contains breadcrumbs and a mobile contents control. Capture hierarchy separately before removing navigation. A single sidebar may omit collapsed branches.
- [getBudgetMonths](https://actualbudget.org/docs/api/reference#getbudgetmonths): a link in a method index points to an `h4` with `id="getbudgetmonths"` and the method name inside inline code. The signature is separately styled HTML, not a conventional fenced code block. The page also contains tables and other method groups.

An importer could scope discovery to `/docs/`, extract the documentation container, preserve the method index and signatures, and generate an entry for `getBudgetMonths` under **API Reference → Budgets**. Calling it a *method* rather than just a heading requires extra evidence. The index is a good counterexample to generic reader mode: a dense list of links may be the most useful content on the page.

## Library shortlist

### Conversion: evaluate `html-to-markdown-rs` first

[Repository](https://github.com/xberg-io/html-to-markdown) · [Rust crate, version reviewed: 4.1.0](https://docs.rs/crate/html-to-markdown-rs/4.1.0) · MIT

Despite the name, it can return a **structured document tree** with `include_document_structure`, not just Markdown. This is the most promising interface found for a native Rust reader.

- [NodeContent](https://docs.rs/html-to-markdown-rs/4.1.0/html_to_markdown_rs/types/enum.NodeContent.html): headings, paragraphs, lists, code with optional language, tables, images, definitions, groups, quotes, formulas and raw blocks.
- [DocumentNode](https://docs.rs/html-to-markdown-rs/4.1.0/html_to_markdown_rs/types/struct.DocumentNode.html): parent/child relationships, generated identifiers and selected HTML attributes. Heading IDs are explicitly documented; other attributes can be silently dropped.
- [Inline annotations](https://docs.rs/html-to-markdown-rs/4.1.0/html_to_markdown_rs/types/enum.AnnotationKind.html): formatting and link targets over byte ranges in text, useful for Rust text rendering.
- [GridCell](https://docs.rs/html-to-markdown-rs/4.1.0/html_to_markdown_rs/types/struct.GridCell.html): row/column spans, headers, text and annotations.

**Deciding question:** can its optional visitor API or another reliable mechanism associate source elements with output nodes after normalization? Check non-heading anchors, inline images, custom signatures, tabs, admonitions and nested table content. A raw-block variant is not a guarantee that unknown markup survives. If correspondence is unreliable, compare with keeping a cleaned DOM and extending our existing block parser.

Avoid a mandatory HTML → Markdown → parsed Markdown round trip. Plain Markdown/GFM has no portable representation for arbitrary destinations, merged cells, tab groups or many documentation-specific elements. Markdown is still useful as an input or export format.

### Discovery and cleanup

| Candidate | What to borrow or evaluate | Caveat |
| --- | --- | --- |
| [docsite-to-md](https://github.com/K4Lok/docsite-to-md) | Rust library/CLI with scoped crawling, manifests, rate limiting and strategies for Docusaurus, MkDocs Material, GitBook, VitePress, Nextra and generic docs. See its [Docusaurus selectors](https://github.com/K4Lok/docsite-to-md/blob/main/src/extractors/docusaurus.rs). | Version reviewed: 0.1.2, MIT or Apache-2.0. [Extractor modules are private](https://github.com/K4Lok/docsite-to-md/blob/main/src/lib.rs) and export focuses on Markdown. Verify access to pre-conversion HTML before adopting. Useful reference even if we don't embed it. |
| [dom_query](https://docs.rs/dom_query/latest/dom_query/) | Rust CSS selection and DOM mutation for removing chrome, normalizing components and rewriting references. | Compare with the existing HTML stack before adding another parser. No automatic understanding of documentation. |
| [Defuddle](https://github.com/kepano/defuddle) | Obsidian Web Clipper's extraction library returns cleaned HTML or Markdown and normalizes code, math and footnotes. | TypeScript upstream; don't assume [Rust port](https://docs.rs/defuddle-rs/latest/defuddle_rs/) parity. |
| [dom_smoothie](https://docs.rs/crate/dom_smoothie/latest) and [Trafilatura Rust port](https://docs.rs/trafilatura/latest/trafilatura/) | Generic article extraction candidates for unknown sites. | Compare against simple `main`/`article` selection. [Mozilla Readability](https://github.com/mozilla/readability/blob/main/Readability.js) explicitly penalizes link density when scoring candidates. Don't assume prose heuristics preserve reference material. |
| [Pandoc](https://pandoc.org/MANUAL.html) and [rehype](https://github.com/rehypejs/rehype) | Pandoc's [semantic AST](https://github.com/jgm/pandoc-types/blob/master/src/Text/Pandoc/Definition.hs) is a useful conversion baseline; rehype offers a pluggable HTML tree transformation ecosystem. | Additional runtime or distribution considerations compared with a Rust library. Neither solves website discovery by itself. |

## Indexing may decide whether packages are optional

Start with page titles, breadcrumbs, heading paths and full text. Add **framework rules** for content boundaries, tabs and callouts. Separately add **API generator rules** for symbols, types, signatures and aliases. Reserve site-specific overrides for gaps.

Before inferring symbols from typography, investigate indexes publishers already generate. These are leads, not verified QuickRef integrations:

- [Sphinx intersphinx](https://www.sphinx-doc.org/en/master/usage/extensions/intersphinx.html): `objects.inv` describes named objects and their destinations. A good first comparison with a curated Dash index.
- [MkDocs search plugin](https://www.mkdocs.org/user-guide/configuration/#search): look for `search/search_index.json` when enabled. Page and section search data isn't necessarily a typed symbol index.
- [rustdoc search](https://doc.rust-lang.org/rustdoc/read-documentation/search.html), Javadoc and Doxygen: investigate generated search data, format stability across versions and whether it can be read without executing downloaded JavaScript.
- [OpenAPI](https://spec.openapis.org/oas/latest.html): where available, use the specification for operations and schemas; mapping them back to the publisher's rendered pages is a separate task.

A sitemap helps find pages, not symbols. A Markdown endpoint may simplify extraction but still needs checking against rendered pages for missing components and anchors.

## Proposed experiment, not a storage commitment

1. **Compare two paths on identical saved pages:** cleaned HTML plus today's block/TextView reader, versus structured conversion plus native rendering. Keep extraction identical to isolate conversion losses. Include a generic reader-mode result for comparison on unknown sites.
2. **Measure navigation and indexing separately.** Compare generated entries with a publisher inventory and an existing docset for the same version. Check named symbols, aliases, type labels and exact landing positions, not just entry counts.
3. **Choose the smallest representation that works.** If the tree wins, map it into a versioned QuickRef-owned model in `quickref-core`, not a third-party serialization. Evaluate keeping sanitized HTML for reconversion and fallback alongside search text, local assets and source mappings. Measure storage overhead before committing to duplicate representations.

Use small, permitted offline fixtures for repeatable comparisons:

| Source | What would expose a bad conversion? |
| --- | --- |
| [Actual Budget](https://actualbudget.org/docs/api/reference) | Missing method index, detached signatures, broken deep links; add an illustrated guide for image handling. |
| [Python](https://docs.python.org/3/) | Lost definitions, qualified names, aliases or Sphinx inventory targets. |
| [Rust standard library](https://doc.rust-lang.org/std/) | Long pages, repeated method names, impl sections and nontrivial anchors. |
| [FastAPI](https://fastapi.tiangolo.com/) and [Vue](https://vuejs.org/guide/introduction.html) | Omitted inactive tabs, warnings or language variants; changed code whitespace. |
| [MDN](https://developer.mozilla.org/en-US/docs/Web/) and [SQLite](https://sqlite.org/docs.html) | Complex tables, older markup and link-heavy indexes. |
| Existing Dash and DevDocs samples | Legacy named anchors, local assets and supplied entries that don't correspond to headings. |

Record missing content, unexpected chrome, code fidelity, table structure, offline asset coverage, unresolved or approximate links, search quality, import cost and time to first readable page. **Silent loss is worse than an explicit fallback.**

For real website imports, bound crawl scope, redirects, page count and asset sizes; respect publisher permissions and rate limits; avoid unintended access to private network destinations. Treat imported content as untrusted. A browser needed to *fetch* a client-rendered site is a separate decision from WebKit used to *display* a difficult offline page. A reader fallback should remain sanitized, offline and isolated from shell APIs. It cannot recover content already discarded during extraction.

## Questions for the next session

1. Is the first success criterion a useful personal library for arbitrary guides, or parity with curated developer symbol search? Which existing docsets would users miss most?
2. Can a structured converter preserve source-to-node correspondence better than the current parser at acceptable complexity? What should happen when it can't?
3. Does an upstream inventory close enough of the indexing gap to make a website the preferred source for API references as well as guides?
4. Which failures justify keeping cleaned HTML, adding WebKit, or explicitly marking a page unsupported?

Related: [GPUI experiment and reader limits](README.md) · [Earlier native vs. embedded reader evaluation](../../docs/gpui-evaluation.md).
