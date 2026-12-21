# QuickRef on macOS

The Apple Silicon disk image on [GitHub Releases](https://github.com/gkarolyi/quickref/releases) is ad-hoc signed for local testing, not notarized. If Gatekeeper blocks the downloaded copy, [build and install locally](../README.md#install) with full Xcode and the Metal compiler. No Apple Developer account is needed. The install task creates and verifies `QuickRef.app` and puts it in `~/Applications` by default.

The [Native release builds workflow](https://github.com/gkarolyi/quickref/actions/workflows/release.yml) builds the app from release tags, verifies the bundle and disk image, and uploads the DMG as a workflow artifact. An Intel installer is not provided for this release.
