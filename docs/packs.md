# Import and build offline documentation

Choose **Discover** to search the DevDocs catalog. Choose **Install** next to the version you want. Try **Ruby on Rails** or **Go**. Discovery and downloading require a connection; the installed documentation does not.

For public static websites, choose **Settings → Import**, paste an HTTPS URL and preview the [website snapshot](#website-snapshots).

For local documentation, choose **Settings → Import** and enter the path to a QuickRef pack, Dash `.docset` directory, or `.zip`, `.tgz`, or `.tar.gz` archive. The archive must contain a single top-level `.docset` directory or the QuickRef pack files at its root. QuickRef copies the content to its app data directory and indexes it into SQLite, so the original can be moved or removed. A source ID and version can be installed only once.

In **Settings → Installed**, you can copy a docset's source ID or remove a particular installed version after confirmation. Use the picker to browse or open symbols, rather than managing symbols in Settings.

Type an installed source name or ID and press **Tab** on its suggestion to scope the picker. For example, type `go`, press **Tab**, then type `struct` to search Go only. Use **All docs** or **Cmd/Ctrl+L** to widen search without clearing the text. `orbit:rotate` works as a one-query scope.

Use **↑/↓** to select a result and **Enter** to open its exact section. **Esc** leaves search, and the Back and Forward buttons (or **Cmd/Ctrl+[** and **Cmd/Ctrl+]**) navigate reader history.

## Website snapshots

Paste a page URL, preview it, then check the source ID, name, snapshot version and scope before choosing **Install offline**. Preview requests the page and checks crawl policy. Installation fetches the documentation again. Use **Cancel** to stop staging. After installation, review any warnings and choose **Open documentation**. Scripts, sign-in flows and interactive widgets aren't supported. Only import material you have permission to copy.

| Start URL | Collection and search examples |
| --- | --- |
| `https://pkg.go.dev/net/http` | Individual Go package; search `http.Get`. |
| `https://pkg.go.dev/github.com/spf13/cobra` | Choose this package or the module's public packages; search `cobra.Command`. |
| `https://pkg.go.dev/std` | Public standard library packages for the detected Go release, not the whole registry. |
| `https://api.rubyonrails.org/` | Rails API classes, modules and methods. The publisher's search index supplies page URLs without executing JavaScript. |
| `https://guides.rubyonrails.org/` | Rails guides and their sections. |
| `https://actualbudget.org/docs/` | Guides and API sections, including `getBudgetMonths`. |
| `https://vertex.degree/` | Mikhail Lavrov’s [Start Doing Graph Theory](https://vertex.degree/) ([CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)). Start at the root for the full contents tree. Search `Handshake lemma` or `Polyhedra`. |

Other sites use page titles, headings and definition terms. This is symbol search, not a full-text index. For a site, use an origin and path that contain the start page, e.g. `https://example.org/docs/`, not an entire domain unless necessary. The crawler follows in-scope links and can also fetch publisher indexes and same-origin images outside that path. For Go, package/module scope comes from the pinned publisher URL; external dependencies and `internal` subtrees aren't recursively imported. Specify an older release in the **URL** to download it. Editing the version field only changes the local label. A `snapshot-…` default identifies the seed response, not a digest of every child page. Reimport with a distinct version label to keep both copies. No automatic refresh.

The CLI uses the same library and importer:

```sh
quickref-cli website preview https://pkg.go.dev/github.com/spf13/cobra --json
quickref-cli website install https://pkg.go.dev/github.com/spf13/cobra@v1.10.2 --mode module
quickref-cli website install https://actualbudget.org/docs/ --name 'Actual Budget' --json
quickref-cli search getBudgetMonths
```

Preview is not a saved job. Installation generates a fresh plan; pass overrides explicitly. Progress goes to stderr. JSON reports include the installed source, page, asset and symbol counts and warnings.

Links prefer the exact offline destination. If a page or fragment is missing, new website imports keep the original same-origin HTTPS URL, including its fragment, when it passes website URL checks. These links open in the system browser only when clicked, just like external links. QuickRef doesn't substitute the top of the page. The live site may have changed or the original link may itself be broken. Rejected destinations remain unlinked. Warnings still count links unavailable offline, including those with browser fallbacks. Existing snapshots do not change; install a new version to get this behavior.

To investigate missing links, add `--diagnose-links` to `quickref-cli website install`. It prints up to 16 distinct unresolved destinations per page and 512 per installation to stderr, omitting query strings. Paths and fragments may still contain sensitive information. JSON stdout and warning counts are unchanged. A missing fragment means the page was installed but the exact destination was not available. An unavailable target can include a page intentionally outside the selected release or package inventory.

The crawler is serial, checks robots rules and stops on server backoff. It rejects private addresses, credentials, nonstandard ports, query variants and cross-origin page redirects. Limits include 2,500 pages, depth 16, 4,096 image URLs and 512 MiB of decoded responses. The importer supports bounded PNG, JPEG and WebP images, not remote embeds or SVG. The reader embeds at most 1 MiB per image and 2 MiB per page. Large imports can take minutes and need temporary space for staging plus the installed copy.

For a manual live GPUI smoke test, set `QUICKREF_WEBSITE_URL` and optionally `QUICKREF_WEBSITE_OUTPUT` (absolute directory), then run `mise exec -- cargo test -p quickref --features ui-tests --frozen --bin quickref capture_live_website -- --ignored --nocapture` with the same headless graphics environment as `mise run render`. This downloads a real snapshot into a temporary library. Normal checks and render tests never run it.

## QuickRef pack v1

A pack is a directory, conventionally ending in `.quickref`, containing:

```text
manifest.json
symbols.json
navigation.json  (optional)
pages/
  index.html
  assets/…
```

`manifest.json` is UTF-8 JSON:

```json
{
  "format_version": 1,
  "id": "orbit",
  "name": "Orbit Toolkit",
  "version": "1.2.0",
  "attribution": "QuickRef contributors · Orbit Toolkit example documentation · CC0 1.0"
}
```

Use a unique stable lowercase ASCII `id` (letters, digits, `.`, `_`, `-`; start with a letter or digit). The version is a display string, not required to be semver. Include attribution and licensing information for content you have permission to distribute.

`symbols.json` is a UTF-8 JSON array:

```json
[
  { "name": "rotate", "kind": "Function", "target": "index.html#rotate%28angle%29" }
]
```

A target is a relative HTML, HTM, or XHTML path under `pages/` and an optional fragment. Percent-encode spaces and literal `#` or `%` in filenames. A fragment should match an HTML `id` or a legacy `<a name>`; matching is case-sensitive. Use portable filenames with `/` separators. No absolute paths, traversal, symlinks, or special files are accepted. Limits are 250,000 symbols, 100,000 content entries, 2 GiB of content, and 8 MiB per indexed page.

### Worked example

[`fixtures/orbit.quickref`](../fixtures/orbit.quickref) is both an importable pack and an authoring example. The build command reads `manifest.json`, `pages/`, and `symbols.tsv` (UTF-8, no header, one `name<TAB>kind<TAB>target` per line) and generates `symbols.json` in a new directory. It also validates and copies `navigation.json` when present. No change to the QuickRef app is needed:

```sh
mise exec -- cargo run --locked -p quickref-core --bin quickref-pack -- build fixtures/orbit.quickref ./example.quickref
mise exec -- cargo run --locked -p quickref-core --bin quickref-pack -- validate ./example.quickref
```

Import `example.quickref` and try `orbit:rotate`. The CLI can also validate [`fixtures/Survey.docset`](../fixtures/Survey.docset). Dash bundles need `Contents/Info.plist`, `Contents/Resources/docSet.dsidx`, and `Contents/Resources/Documents`. If no version is supplied by the plist, QuickRef shows `unknown`. To install another version of a Dash docset, import a separate local bundle. QuickRef does not fetch Dash or Zeal catalogs, feeds or archives.

QuickRef supports a standard `searchIndex` table and the [legacy ZDash layout used by Zeal](https://github.com/zealdocs/zeal/blob/878dbdc9/src/libs/registry/docset.cpp#L489-L511): `ZTOKEN`, `ZTOKENTYPE`, `ZTOKENMETAINFORMATION`, and `ZFILEPATH`. A nonempty `ZANCHOR` takes precedence over a fragment embedded in `ZPATH`. Both formats use the same local page and fragment validation. Other index schemas are not supported. The [legacy test fixture](../fixtures/legacy-dash) builds its SQLite index from SQL without downloading a docset.

### Native reader

QuickRef rebuilds imported pages as sanitized HTML and renders them with native controls. It strips scripts, imported styles, interactive widgets, and remote image sources, and embeds bounded local PNG, JPEG, GIF, and WebP images resolved inside the installed copy. Validated relative links stay inside the same installation. An explicit HTTP(S) link opens in the system browser only when activated. See [reader behavior and limits](native-reader.md).

### Optional book contents

To give readers a **Contents** tree in reading order, add `navigation.json` beside `symbols.json`. This is an optional part of pack v1. It does not replace the alphabetical symbol index. For example:

```json
[
  { "id": "part-1", "title": "I. Foundations" },
  { "id": "graphs", "parent": "part-1", "title": "1. Graphs", "target": "graphs.html" },
  { "id": "degrees", "parent": "graphs", "title": "1.1 Degrees", "target": "graphs.html#degrees" },
  { "id": "trees", "parent": "part-1", "title": "2. Trees", "target": "trees.html" }
]
```

- Use a flat UTF-8 JSON array. Give each entry a unique, stable `id` within this pack and a `title`. IDs are case-sensitive. Titles may repeat. Entries with the same parent appear in array order, not alphabetical order.
- `parent` is another entry's ID. Omit it or use `null` for a root. Parents can appear anywhere in the file; missing parents and cycles are errors.
- Omit `target` or use `null` for a group. Otherwise use a pack-relative HTML target as in `symbols.json`. The page must exist, and a fragment must match an `id` or `<a name>` retained by the reader. No external URLs, traversal or queries. Multiple entries can point to the same destination.
- Targets need not have symbols. QuickRef links each destination to the first symbol with the same decoded page and fragment in that installed version. Do not supply symbol IDs in the pack.
- Limits: 16 MiB for `navigation.json`, 1–50,000 entries, 64 levels, 256 bytes per ID, 500 bytes per title and 8,192 bytes per target. IDs and titles must be nonblank and contain no control characters. Invalid metadata prevents installation.

Use `quickref-cli toc <source-id> --version <version>` to inspect an installed tree. Without a tree, the symbol index still works.

#### Older book packs

If `navigation.json` is absent, QuickRef also recognizes `pages/quickref-book.html` in new and previously installed packs. The older convention uses headings in reading order with one local link per heading, from `h1` through `h6`. Destinations are relative to this file. External links are ignored. The contents file itself needs no symbol.

```html
<h1><a href="part-one.html">I. Foundations</a></h1>
<h2><a href="graphs.html">1. Graphs</a></h2>
<h3><a href="graphs.html#degrees">1.1 Degrees</a></h3>
```

New website snapshots can include a tree when the importer recognizes the publisher’s navigation. The Vertex importer uses the publisher’s table of contents, materializes CSS numbering and indexes named statements. Standard figures, tables, simple question disclosures and Pandoc math spans are reusable without a tree.
