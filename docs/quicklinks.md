# Quicklinks on macOS

Install and open the bundled `QuickRef.app` once so Launch Services registers `quickref://`. The standalone executable does not register the scheme.

In Raycast, use **Create Quicklink**. For Tinycast or another launcher, substitute its URL-encoded argument placeholder for `{argument}`.

| Name | URL template |
| --- | --- |
| Search QuickRef | `quickref://search?q={argument}` |
| Search Go | `quickref://search?q=go:{argument}` |
| Open exact symbol | `quickref://show?ref={argument}` |

## Search

Use the same query as `quickref-cli search`: `HashMap`, `rust:HashMap` or `HashMap::get`. A known source ID or display name before a single colon scopes the search. `::` stays part of the symbol. Use `quickref-cli list` to check installed IDs.

QuickRef opens the top result immediately and keeps the picker focused. Type to refine, press Enter to choose another result, or Esc to dismiss the picker and keep reading. Back returns to the previous page. An empty query or no matches leaves the page unchanged. Typing in the picker never automatically opens a result.

## Show

Use a case-sensitive `quickref-cli show` reference: `SOURCE:SYMBOL`, `SOURCE@VERSION:SYMBOL`, or a local `installed-N` ID from `quickref-cli search`. Prefer named references for shared links; IDs belong to one profile. A unique match opens at its anchor without the picker. Multiple matches appear in the picker for selection. A missing symbol shows an error without replacing the page.

## Test the handoff

With matching documentation installed, try these commands with QuickRef quit, running, and after closing the window with ⌘W:

```sh
open 'quickref://search?q=HashMap'
open 'quickref://search?q=go:http.Get'
open 'quickref://show?ref=python@3.13:dict.get'
```

Encode the argument once as a query value: use `%2B` for a literal plus, `%26` for `&`, `%23` for `#`, and `%20` or `+` for spaces. Values are limited to 4096 UTF-8 bytes. Extra parameters and fragments are not supported.
