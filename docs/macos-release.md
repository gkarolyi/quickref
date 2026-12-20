# QuickRef on macOS

For everyday use, [install locally with mise](../README.md#install). It builds a native `QuickRef.app` on your Mac and installs it into `~/Applications`. The bundle is ad-hoc signed during the build; it doesn't require an Apple Developer account.

For a portable test artifact, open **Actions → macOS build → Run workflow**, then download `QuickRef-macOS-universal` from the completed run. The DMG contains both Apple Silicon and Intel architectures. It is ad-hoc signed, not notarized, so macOS may block it when downloaded. If it does, use the local mise install instead. The workflow does not publish a release or require any signing secrets.

The workflow also uploads `QuickRef-macOS-screenshots`, captured from the packaged app. It includes the unified title bar and a scoped search opened through macOS Launch Services. If the runner allows keyboard injection, it also captures Settings opened via **⌘+,**.
