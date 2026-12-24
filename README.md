# QuickRef

QuickRef is an offline documentation browser inspired by Dash, Zeal, and DevDocs. It aims to be minimal, to look and feel like dev tooling, and to get out of the way so you can find the right documentation quickly.

QuickRef is free and open source, and written in Rust with GPUI for native performance. Instead of using a web view to render docs, it includes its own native format and renderer.

# Features

1. Install popular docsets from the DevDocs and Dash catalogs
2. Fast global search across all docsets
3. Fast symbol search within the same docset
4. Global hotkey for instant search
5. `quickref-cli` CLI tool for terminal access (for humans or agents)
6. A couple of themes
7. quicklinks for raycast/tinycast integration

# Planned features

- import any documentation website as a docset
- MCP server
- customizable themes

# Install

See [GitHub Releases](https://github.com/gkarolyi/quickref/releases) for downloads, or alternatively build from source with `mise run install`.

# Offline CLI lookup

Use `quickref-cli list` to find the source ID and version in your desktop library. For example, for an installed book with ID `book` and version `1`:

```sh
quickref-cli toc book --version 1
quickref-cli search 'geometry vectors' --source book --version 1
quickref-cli show installed-42  # replace with an ID printed by toc or search
```

`toc` lists the table of contents in reading order. `--version` is optional for a single installed version. Search can combine a chapter title with a symbol name; direct name matches come first.

Add `--json` for machine-readable output. `toc` returns an array in preorder: `id` and `parent` describe the hierarchy, `depth` starts at zero, and each entry includes `title`, `target` and `symbol_id`. Pass a non-null `symbol_id` to `show`, not the navigation `id`. A docset without navigation returns `[]`; use `search` instead.

# Contributing

Contributions welcome!

## Releasing QuickRef (maintainers and agents)

**Build release binaries on GitHub Actions, not on the local machine.** Don't run `mise run build`, `mise run install`, local packaging, or cross-compilation for a release. Reuse passing checks for the tested revision; don't rerun the full test and render suites just to tag it.

1. When a release is authorized, fetch `origin` and tags. Confirm a clean tree, the tested `dev` revision, and an unused `vX.Y.Z` tag. Review any divergence from `origin/master` before merging.
2. On `dev`, set `version` to `X.Y.Z` in all three `crates/*/Cargo.toml` files. Run `mise exec -- cargo metadata --offline --format-version 1 >/dev/null` to refresh `Cargo.lock` without compiling. Review the diff for unrelated changes, commit the bump, and push `dev`.
3. Update `master` from `origin/master` with `git pull --ff-only origin master` while on `master`, merge the prepared `dev`, then create an annotated tag on the release commit: `git tag -a vX.Y.Z -m 'QuickRef vX.Y.Z'`. Push only `master` and that tag: `git push --atomic origin master refs/tags/vX.Y.Z`.
4. The tag triggers [Native release builds](.github/workflows/release.yml). Check the run for the tagged commit with `gh run list --workflow release.yml --commit "$(git rev-parse 'vX.Y.Z^{commit}')"`. Let CI run remotely; report the run URL rather than waiting locally unless asked to monitor it.
5. After all three builds succeed, CI publishes a GitHub Release with generated notes, the macOS arm64 DMG, and both Linux tarballs (x86_64 and aarch64). The release title must match the stable semantic version tag exactly, e.g. `v0.3.0` or `v1.0.0`. Manual workflow runs build artifacts only. Verify with `gh release view vX.Y.Z`; if a job fails, inspect the run and retry the failed jobs rather than building locally or creating a duplicate release.
