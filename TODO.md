# Planned work

- [x] Reduce time to final search results on large libraries (see `mise run bench:paint`).
- [x] Make the outline resizable and scroll-synchronized, and persist its width and reading position.
- [x] Polish tables, code language labels, copy confirmation, and adjustable reader typography.
- [x] Add offline documentation-fidelity fixtures for Go, Python, MDN, PostgreSQL, and Rails.
- [x] Preview linked symbols on hover.
- [x] Evaluate [website import approaches](docs/website-import-evaluation.md) without replacing existing importers.
- [x] Import [static documentation sites directly from a URL](docs/packs.md#website-snapshots).
- [x] Browse installed docset versions and open their home page or paginated symbol index.
- [x] Search, install and open docsets from the command palette.
- [x] Add `quickref-cli` with offline lookup, discovery, installation, JSON, command help and an exportable agent skill.
- [x] Summon global search on macOS and Linux/X11 while QuickRef is running.
- [ ] Add native Wayland global shortcuts where the compositor supports them.
- [ ] Add native menus, broader app state restoration and accessibility coverage.
- [ ] Add developer integrations: Raycast, MCP and Zed.
- [ ] Add a font picker and improve the default font.
- [x] Limit discovery and automatic installation to DevDocs in the app and CLI. Remove Dash/Zeal catalog and feed requests and direct Dash downloads, but keep local `.docset` imports.
