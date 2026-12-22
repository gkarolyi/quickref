#!/usr/bin/env bash
set -euo pipefail

# Called through mise with the pinned toolchain, from the repository root.
platform=$(uname -s)
case "$platform" in
  Darwin|Linux) ;;
  *) printf 'This install task supports macOS and Linux.\n' >&2; exit 1 ;;
esac
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked -p quickref -p quickref-cli
binary="$CARGO_TARGET_DIR/release/quickref"

if [[ "$platform" == Linux ]]; then
  destination=${QUICKREF_INSTALL_DIR:-"$HOME/.local/bin"}
  mkdir -p "$destination"
  install -m 755 "$binary" "$destination/quickref"
  printf 'Installed %s/quickref\n' "$destination"
else
  destination=${QUICKREF_INSTALL_DIR:-"$HOME/Applications"}
  mkdir -p "$destination"
  staging=$(mktemp -d "$destination/.quickref-install.XXXXXX")
  trap 'rm -rf "$staging"' EXIT
  bash scripts/bundle-macos.sh "$binary" "$staging/QuickRef.app"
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
fi

bindir=${QUICKREF_INSTALL_DIR:-"$HOME/.local/bin"}
mkdir -p "$bindir"
install -m 755 "$CARGO_TARGET_DIR/release/quickref-cli" "$bindir/quickref-cli"
printf 'Installed %s/quickref-cli\n' "$bindir"
if [[ ! $(command -v quickref-cli || true) -ef "$bindir/quickref-cli" ]]; then
  printf 'Warning: add %s to the front of your PATH to run the installed quickref-cli.\n' "$bindir" >&2
  printf '  export PATH=%q:"$PATH"\n' "$(cd "$bindir" && pwd)" >&2
fi
