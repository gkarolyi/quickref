# QuickRef development

- Leave `README.md` to the project owner. Do not edit it unless explicitly asked.
- Use the tasks in [mise.toml](mise.toml) with the mise-pinned Rust toolchain.
- Run `mise run check` after changes, and `mise run render` for UI changes. Inspect the affected captures under `artifacts/gpui/`; offscreen tests do not verify OS window integration.
- Keep tests offline and deterministic after dependency setup. Use the bundled fixtures rather than downloading docs or starting a desktop session for automated tests.

## Releasing QuickRef (maintainers and agents)

**Build release binaries on GitHub Actions, not on the local machine.** Don't run `mise run build`, `mise run install`, local packaging, or cross-compilation for a release. Reuse passing checks for the tested revision; don't rerun the full test and render suites just to tag it.

1. When a release is authorized, fetch `origin` and tags. Confirm a clean tree, the tested `dev` revision, and an unused `vX.Y.Z` tag. Review any divergence from `origin/master` before merging.
2. On `dev`, set `version` to `X.Y.Z` in all three `crates/*/Cargo.toml` files. Run `mise exec -- cargo metadata --offline --format-version 1 >/dev/null` to refresh `Cargo.lock` without compiling. Review the diff for unrelated changes, commit the bump, and push `dev`.
3. Update `master` from `origin/master` with `git pull --ff-only origin master` while on `master`, merge the prepared `dev`, then create an annotated tag on the release commit: `git tag -a vX.Y.Z -m 'QuickRef vX.Y.Z'`. Push only `master` and that tag: `git push --atomic origin master refs/tags/vX.Y.Z`.
4. The tag triggers [Native release builds](.github/workflows/release.yml). Check the run for the tagged commit with `gh run list --workflow release.yml --commit "$(git rev-parse 'vX.Y.Z^{commit}')"`. Let CI run remotely; report the run URL rather than waiting locally unless asked to monitor it.
5. After all three builds succeed, CI publishes a GitHub Release with generated notes, the macOS arm64 DMG, and both Linux tarballs (x86_64 and aarch64). The release title must match the stable semantic version tag exactly, e.g. `v0.3.0` or `v1.0.0`. Manual workflow runs build artifacts only. Verify with `gh release view vX.Y.Z`; if a job fails, inspect the run and retry the failed jobs rather than building locally or creating a duplicate release.
