# QuickRef on macOS

The Apple Silicon disk image on [GitHub Releases](https://github.com/gkarolyi/quickref/releases) is ad-hoc signed for local testing, not notarized. If Gatekeeper blocks the downloaded copy, [build and install locally](../README.md#install) with full Xcode and the Metal compiler. No Apple Developer account is needed. The install task creates and verifies `QuickRef.app` and puts it in `~/Applications` by default.

The [Native release builds workflow](https://github.com/gkarolyi/quickref/actions/workflows/release.yml) builds the app from release tags, verifies the bundle and disk image, and uploads the DMG as a workflow artifact. An Intel installer is not provided for this release.

## Install the command line tool

Move `QuickRef.app` to Applications and open it. Choose **Install Command Line Tool** in the Settings sidebar (⌘,) or search for `cli` in the command palette (⇧⌘P). This creates `~/.local/bin/quickref-cli` as a symlink to `QuickRef.app/Contents/MacOS/quickref-cli`. Updating the app in place updates the CLI too. No administrator access is needed.

Run `quickref-cli --help` in Terminal. If the command isn't found, add `export PATH="$HOME/.local/bin:$PATH"` to your shell startup file and start a new shell.

`mise run install` performs both steps. `QUICKREF_INSTALL_DIR` overrides the destination for both the app and the link in that task. If a previous install left a standalone executable, or another link already occupies the destination, inspect it and move it aside before retrying. Neither installer replaces a conflicting file.
