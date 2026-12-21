# QuickRef UX review: look up a symbol without losing your place

First pass over the [screenshot gallery](../screenshots/README.md), not a usability test. The strongest existing features are the compact toolbar, keyboard scope chips, exact symbol handoff and independent reader zoom. Keep those. The biggest opportunity is to separate **finding the next symbol** from **managing installed documentation**.

## Chosen direction: compact centered picker

![Toolbar search scoped to Python 3.14](lookup-compact.svg)

In [scoped search](../screenshots/search-docset-scope.png), the dropdown obscures the document header, repeats the same source and version on every row, and competes with the selected outline item and bright anchor box. Meanwhile [Installed](../screenshots/settings-installed-symbol-pagination.png) offers another symbol list, one page at a time.

Keep search centered in the toolbar. Let results temporarily cover the top of the document without shifting it or replacing the outline. Use one dropdown for both entry points; the scope chip tells them apart.

- **⌘/Ctrl+L** searches all docs. Keep Tab scoping, `source:query` and Quicklinks. Show source and version per global result; identical names must be distinguishable.
- **⌘/Ctrl+K** or clicking the reader’s source/version searches that exact installed version. Start with a browsable list. With no current source, open global search. “All docs” widens the scope without clearing the query; offer it directly on zero matches.
- **Arrows** change the candidate, not the page. **Esc** restores focus without touching scroll or history. **Enter** opens the exact anchor and adds one history entry. Back returns to the previous reading position. Test long names, duplicate versions, narrow windows and a hidden outline.
- **⌘/Ctrl+F** finds text on this page. Borrow [Dash’s filterable contents](https://kapeli.com/dash_guide#tableOfContents): highlight text matches and filter the outline to matching headings, without hiding body matches when no heading matches. Clearing Find restores the full outline. Never put docset results here.

## Appearance

**Tokyo Night is the default working theme** for new mockups and prototypes. Use the compact picker above for layout and the top-right preview below for colors.

![Terminal-inspired palette comparison](lookup-themes.png)

Offer a live preview under Aa without navigating away. Keep the original blue-grey as a neutral option alongside Solarized Dark, Tokyo Night, Gruvbox Dark and Catppuccin Mocha. These are adaptations, not exact terminal palettes. Apply shared colors to the shell, reader, selection, anchor and code tokens. Preserve image colors. Check contrast on selected rows and imported code before shipping.

## Tokyo Night screen concepts

- [First launch](onboarding.svg) — select several docsets, browse the full catalog, import local files or open the bundled sample. The selections shown illustrate user choices, not automatic downloads.
- [Library](library.svg) — a full-window view with version-specific search and an actions menu. Return to the reader without losing your place.
- [Reader with search closed](reader.svg) — grouped outline, slim destination marker and copyable examples. Use the source document’s actual structure and content.

These are static design proposals. Names, versions, storage totals and page text are illustrative.

## Next, in order

1. **Make arrival clear.** In the [legacy reader](../screenshots/reader-legacy-dash-docset.png) the blue box marks an empty anchor beside the heading. Mark the visible destination briefly instead. Keep a distinct, persistent keyboard focus indicator. Put source/version together above the document; avoid repeating the title when the imported page already supplies it. Keep attribution accessible.
2. **Make Settings a Library.** The [Mac empty state](../screenshots/macos-settings-keyboard-shortcut.png) says no sources are installed behind visible Python docs. Label bundled samples and offer direct Discover and Import actions. Replace paginated Browse with “Search this version”, Update where available, and Remove with version-specific confirmation. Keep source IDs copyable for Quicklinks.
3. **Make recovery local.** [No catalog matches](../screenshots/settings-discover-no-results.png) still shows an installed docset in the details pane. Clear unrelated details when filtering; keep active transfers visible separately. Preserve stage and byte feedback. Add a file/folder chooser alongside paste and put a plain-language fix before the [raw import error](../screenshots/settings-import-error.png).

## What would justify GPUI?

Use the same offline task in both shells: start at `rotate`, find `rotateAxis` in the current version, cancel once, reopen, commit, then go Back. Repeat from a scoped Quicklink. Record wrong-version opens, keystrokes, scroll/focus restoration and whether the page stays visible. Compare the same design on the same Mac before attributing speed to the toolkit.

For agent use, have each harness select by accessible name, assert the active version and anchor, and capture a screenshot without screen coordinates. Record any custom test hooks required. Then apply the [GPUI evaluation’s reader, accessibility, packaging and performance checks](gpui-evaluation.md). A better layout alone is a reason to ship the layout, not to port the shell.
