# QuickRef

QuickRef is an offline documentation browser inspired by Dash, Zeal, and DevDocs. It aims to be minimal, to look and feel like dev tooling, and to get out of the way so you can find the right documentation quickly.

QuickRef is free and open source, and written in Rust with GPUI for native performance. Instead of using a web view to render docs, it includes its own native format and renderer.

# Features

1. Install popular docsets from the DevDocs and Dash catalogs
2. Fast global search across all docsets
3. Fast symbol search within the same docset
4. Global hotkey for instant search
5. `quickref-cli` CLI tool for terminal access (for humans or agents)
6. A couple of themes
7. quicklinks for raycast/tinycast integration

# Planned features

- import any documentation website as a docset
- MCP server
- customizable themes

# Install

See [GitHub Releases](https://github.com/gkarolyi/quickref/releases) for downloads, or alternatively build from source with `mise run install`.

# Offline CLI lookup

Use `quickref-cli list` to find the source ID and version in your desktop library. For example, for an installed book with ID `book` and version `1`:

```sh
quickref-cli toc book --version 1
quickref-cli search 'geometry vectors' --source book --version 1
quickref-cli show installed-42  # replace with an ID printed by toc or search
```

`toc` lists the table of contents in reading order. `--version` is optional for a single installed version. Search can combine a chapter title with a symbol name; direct name matches come first.

Add `--json` for machine-readable output. `toc` returns an array in preorder: `id` and `parent` describe the hierarchy, `depth` starts at zero, and each entry includes `title`, `target` and `symbol_id`. Pass a non-null `symbol_id` to `show`, not the navigation `id`. A docset without navigation returns `[]`; use `search` instead.

# Contributing

Contributions welcome!
