# QuickRef for Raycast

This is a local macOS extension, not a Raycast Store listing. It searches your installed QuickRef docsets, including custom imports. Results carry their docset and version; opening one takes you to its exact page and anchor in QuickRef.

1. [Install or update QuickRef](../README.md#install), open `QuickRef.app` at least once, and install a docset in Settings.
2. From the `raycast/` directory of this repository, run:

   ```sh
   mise exec -- bun install --frozen-lockfile
   mise exec -- bun --bun run dev
   ```

3. In Raycast, run **Search Documentation** (QuickRef). Type a symbol, optionally choose a source from **All Docsets**, and press **Enter** on a result. The extension finds QuickRef in `~/Applications` or `/Applications`. For another location, set **QuickRef.app Path** in the extension's preferences.

The extension calls the installed QuickRef binary with fixed arguments and reads JSON from its read-only SQLite index. It does not launch the app during search, open a local server, or make network requests. Raycast hands QuickRef an indexed symbol ID when you select a result.

Run `mise exec -- bun --bun run check` from this directory to type-check the extension, or `mise exec -- bun --bun run ray build` to build it with Raycast's CLI. QuickRef's Linux desktop smoke exercises the same CLI queries against fixture docsets and verifies exact-symbol handoff to the real reader for both warm and cold launches; configuring the extension and invoking it in Raycast requires macOS.
