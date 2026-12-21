# QuickRef design direction

Keep the app fast, native, keyboard-first, and focused on developer references. Dash's toolbar, sidebar, and reader are a good starting point; Zed is a reference for compact control density, keyboard navigation, and visible focus.

![Centered picker concept](lookup-compact.svg)

- Use one centered picker for scoped and global lookups. Results overlay the reader without moving it. The scope chip identifies the exact installed version; global results show source and version to distinguish duplicates.
- Arrow keys move the selection, not the document. Escape cancels without adding history. Enter opens the exact destination. Back should restore the prior reading position.
- Keep document Find separate from symbol search. Highlight text in the document and filter the outline when headings match.
- Keep Settings focused on management: installed versions, discovery, and local import. Show transfer progress and offer actionable errors without burying downloads when filters change.

The [onboarding](onboarding.svg), [library](library.svg), and [reader](reader.svg) mockups illustrate the direction, not an exact specification. [Tokyo Night and alternative palette concepts](lookup-themes.png) guide shared colors for chrome, focus, and code. Preserve original image colors.

For regression checks, start at `rotate` in the offline Orbit fixture. Find `rotateAxis` in the current version, cancel once, repeat and open the result, then go Back. Include duplicate versions, long names, narrow windows, and a hidden outline. Check focus, scroll position, and wrong-version opens in addition to visual appearance.
