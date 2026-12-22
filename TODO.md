# Planned work

- [ ] Measure keystroke-to-paint latency on large multi-docset libraries; move expensive lookups off the UI thread if needed.
- [ ] Make the outline resizable and scroll-synchronized, and persist its width and reading position.
- [ ] Polish tables, code language labels, copy confirmation, and adjustable reader typography.
- [ ] Add offline documentation-fidelity fixtures for Go, Python, MDN, PostgreSQL, and Rails. Evaluate [website import approaches](docs/document-import-research.md) without replacing existing importers.
- [ ] Add native menus, a global summon shortcut, app state restoration, and accessibility coverage.
- [ ] Add developer integrations: CLI, Raycast, MCP, and Zed.
- [ ] UI fixes:
	- show that docset is installed in discover view
	- allow picking from different versions of language for query scoping
	- clicking docset name dropdown should allow picking another docset to browse in a dropdown listing installed docsets
	- homepage on new session should show page from last session, app should have global search activated on startup
	- some symbol references in code are clickable and some aren't
	- replace 'find on page' and 'jump to symbol' with 'help', help should be a tab inside settings showing all keyboard shortcuts
- [ ] feature ideas:
	- quickref-cli for full featured access to docsets, drivable by agents
	- quick preview when hovering over symbol links
	- discover and install docsets from command palette
	- website importer to install arbitrary documentation from the docsite
