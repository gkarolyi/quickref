# Import and build offline documentation

Choose **Settings → Discover** to search DevDocs or Dash/Zeal. Select a docset and version, then choose **Download & install**. Try **Ruby on Rails** or **Go** in DevDocs. Discovery and downloading require a connection; the installed documentation does not.

For local documentation, choose **Settings → Import** and enter the path to a QuickRef pack, Dash `.docset` directory, or `.zip`, `.tgz`, or `.tar.gz` archive. The archive must contain a single top-level `.docset` directory or the QuickRef pack files at its root. QuickRef copies the content to its app data directory and indexes it into SQLite, so the original can be moved or removed. A source ID and version can be installed only once.

Choose **Settings → Installed** and select **Browse** on a version to see its indexed symbols without typing a query. Select a symbol to open its section in the reader, or press **Esc** to close Settings without changing your page.

Type an installed source name or ID and press **Tab** on its suggestion to scope the textbox. For example, type `go`, press **Tab**, then type `struct` to search Go only. Click the scope chip or press **Backspace** on an empty query to clear it. `orbit:rotate` still works as a one-query scope.

Press **Cmd/Ctrl+L** to focus search, use **↑/↓** to select a result, and press **Enter** to open its exact section. **Esc** leaves search, and the Back and Forward buttons (or **Alt+←/→**) navigate the reader history. The outline groups indexed symbols on the current page by kind.

## QuickRef pack v1

A pack is a directory, conventionally ending in `.quickref`, containing:

```text
manifest.json
symbols.json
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

[`fixtures/orbit.quickref`](../fixtures/orbit.quickref) is both an importable pack and an authoring example. The build command reads `manifest.json`, `pages/`, and `symbols.tsv` (UTF-8, no header, one `name<TAB>kind<TAB>target` per line) and generates `symbols.json` in a new directory. No change to the QuickRef app is needed:

```sh
mise exec -- cargo run --locked -p quickref-core --bin quickref-pack -- build fixtures/orbit.quickref ./example.quickref
mise exec -- cargo run --locked -p quickref-core --bin quickref-pack -- validate ./example.quickref
```

Import `example.quickref` and try `orbit:rotate`. The CLI can also validate [`fixtures/Survey.docset`](../fixtures/Survey.docset). Dash bundles need `Contents/Info.plist`, `Contents/Resources/docSet.dsidx`, and `Contents/Resources/Documents`. If no version is supplied by the plist, QuickRef shows `unknown`. Automatic updates and removal in the app are not supported.

QuickRef supports a standard `searchIndex` table and the [legacy ZDash layout used by Zeal](https://github.com/zealdocs/zeal/blob/878dbdc9/src/libs/registry/docset.cpp#L489-L511): `ZTOKEN`, `ZTOKENTYPE`, `ZTOKENMETAINFORMATION`, and `ZFILEPATH`. A nonempty `ZANCHOR` takes precedence over a fragment embedded in `ZPATH`. Both formats use the same local page and fragment validation. Other index schemas are not supported. The [legacy test fixture](../fixtures/legacy-dash) builds its SQLite index from SQL without downloading a docset.

### Passive reader

Imported pages are parsed and rebuilt as passive HTML. The app never serves the original files to its privileged webview. It displays the rebuilt page in an opaque, sandboxed frame that cannot run scripts and has a deny-by-default Content Security Policy. No URL from the document is loaded by the webview. QuickRef embeds bounded local raster images (PNG, JPEG, GIF, WebP) after resolving them inside the installed copy. Imported CSS, SVG, forms, interactive widgets, and document links are not active; navigate by search and outline instead. Pages use a built-in stylesheet and are read as UTF-8. A stale or missing fragment lands on the page without an exact jump.
