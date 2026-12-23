#!/usr/bin/env bash
set -euo pipefail

# Build a standalone, ad-hoc-signed .app from the native executable.
binary=${1:?usage: bundle-macos.sh BINARY QuickRef.app}
app=${2:?usage: bundle-macos.sh BINARY QuickRef.app}
version=$("$binary" --version)
version=${version#QuickRef }
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  printf 'Unexpected QuickRef version: %s\n' "$version" >&2
  exit 1
fi
if [[ -e "$app" || -L "$app" ]]; then
  printf 'Bundle destination already exists: %s\n' "$app" >&2
  exit 1
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$binary" "$app/Contents/MacOS/quickref"
cli="$app/Contents/MacOS/quickref-cli"
install -m 755 "$(dirname "$binary")/quickref-cli" "$cli"
install -m 644 "$(dirname "$0")/../assets/app-icon.icns" "$app/Contents/Resources/QuickRef.icns"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleDisplayName</key><string>QuickRef</string>
    <key>CFBundleExecutable</key><string>quickref</string>
    <key>CFBundleIconFile</key><string>QuickRef.icns</string>
    <key>CFBundleIdentifier</key><string>org.quickref.native</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>QuickRef</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleURLTypes</key>
    <array><dict>
        <key>CFBundleURLName</key><string>org.quickref.native</string>
        <key>CFBundleTypeRole</key><string>Viewer</string>
        <key>CFBundleURLSchemes</key><array><string>quickref</string></array>
    </dict></array>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
# Sign nested executables before sealing the enclosing bundle.
codesign --force --sign - "$cli"
codesign --verify --strict "$cli"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
