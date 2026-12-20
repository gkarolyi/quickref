#!/usr/bin/env bash
set -euo pipefail

# Run from the repository through mise, which selects the pinned tools.
export CARGO_TARGET_DIR="$PWD/target"
case "$(uname -s)" in
  Darwin)
    destination=${QUICKREF_INSTALL_DIR:-"$HOME/Applications"}
    APPLE_SIGNING_IDENTITY=- bun --bun run tauri build --bundles app -- --locked
    mkdir -p "$destination"
    # Stage a fresh bundle so updating doesn't leave stale resources behind.
    staging=$(mktemp -d "$destination/.quickref-install.XXXXXX")
    trap 'rm -rf "$staging"' EXIT
    /usr/bin/ditto "$CARGO_TARGET_DIR/release/bundle/macos/QuickRef.app" "$staging/QuickRef.app"
    if [[ -e "$destination/QuickRef.app" ]]; then
      mv "$destination/QuickRef.app" "$staging/previous.app"
    fi
    if ! mv "$staging/QuickRef.app" "$destination/QuickRef.app"; then
      if [[ -e "$staging/previous.app" ]]; then
        trap - EXIT
        mv "$staging/previous.app" "$destination/QuickRef.app"
        rm -rf "$staging"
      fi
      exit 1
    fi
    printf 'Installed %s/QuickRef.app\n' "$destination"
    ;;
  Linux)
    destination=${QUICKREF_INSTALL_DIR:-"$HOME/.local/bin"}
    bun --bun run tauri build --no-bundle -- --locked
    mkdir -p "$destination"
    install -m 755 "$CARGO_TARGET_DIR/release/quickref" "$destination/quickref"
    printf 'Installed %s/quickref\n' "$destination"
    ;;
  *)
    printf 'This install task supports macOS and Linux.\n' >&2
    exit 1
    ;;
esac
