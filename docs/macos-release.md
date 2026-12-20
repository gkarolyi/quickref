# Release QuickRef for macOS

The **macOS release** workflow builds one universal DMG for both Apple Silicon and Intel. It uses the Rust and Bun versions pinned in `mise.toml` and checks both architectures and the app signature before uploading the DMG.

## Try the build without Apple credentials

Once the workflow is on the default branch, open **Actions → macOS release → Run workflow**. Download the `QuickRef-macOS-universal` artifact from the run. This DMG is ad-hoc signed for local testing, not notarized for distribution. The manual workflow never creates a GitHub release.

On a Mac, open a Dash/Zeal page in QuickRef and verify the two outstanding checks in [TODO.md](../TODO.md): symbol spelling with automatic correction enabled, and reader-only text resizing with ⌘+ / ⌘− while the page has focus.

## Configure signing and notarization

Create a **Developer ID Application** certificate and an App Store Connect API key, then add these repository Actions secrets. Follow [Tauri’s macOS signing guide](https://v2.tauri.app/distribute/sign/macos/) for exporting the certificate and obtaining the key.

| Secret | Value |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | Full `Developer ID Application: …` identity name |
| `APPLE_CERTIFICATE` | Base64-encoded `.p12` export containing the certificate and private key |
| `APPLE_CERTIFICATE_PASSWORD` | Password used for that `.p12` export |
| `APPLE_API_ISSUER` | App Store Connect issuer ID |
| `APPLE_API_KEY` | App Store Connect key ID |
| `APPLE_API_KEY_BASE64` | Base64-encoded App Store Connect `.p8` private key |

Encode binary or key files with `openssl base64 -A -in <file>`. Store the result in GitHub Secrets, not in the repository.

## Cut a release

1. Update the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `package.json`; regenerate `Cargo.lock` and commit the version bump. Run `mise run check`.
2. Push the version commit and a matching tag, for example `git tag v0.1.0 && git push origin v0.1.0`.
3. The workflow validates the tag, signs and notarizes the bundle, checks the stapled ticket, and attaches the DMG to a **draft** GitHub release. Review the release notes, download the DMG, and confirm it opens on a Mac before publishing the draft.
