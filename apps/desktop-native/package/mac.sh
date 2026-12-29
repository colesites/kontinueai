#!/bin/bash
# Builds the app and puts it in a Mac app bundle: target/Kontinue AI Native.app
# It has its own name and id, so it runs beside the Kontinue AI you have installed.
# Not signed for others: that needs your Apple certificate and notarisation.
set -euo pipefail
cd "$(dirname "$0")/.."

[ "${1:-}" = "--no-build" ] || cargo build --release
built=target/release/kontinue-desktop
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="target/Kontinue AI Native.app"
new=$(mktemp -d "target/bundle.XXXXXX")
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp "$built" "$new/Contents/MacOS/kontinue-desktop"
cp assets/icon.icns "$new/Contents/Resources/icon.icns"
cp Info.plist "$new/Contents/Info.plist"
put() { /usr/libexec/PlistBuddy -c "Add :$1 $2 ${3:-}" "$new/Contents/Info.plist"; }
put CFBundleName string "Kontinue AI Native"
put CFBundleDisplayName string "Kontinue AI Native"
put CFBundleIdentifier string ai.kontinue.native
put CFBundleExecutable string kontinue-desktop
put CFBundleIconFile string icon
put CFBundlePackageType string APPL
put CFBundleShortVersionString string "$version"
put CFBundleVersion string "$version"
put LSMinimumSystemVersion string 11.0
put LSApplicationCategoryType string public.app-category.developer-tools
put NSHighResolutionCapable bool true
# kontinueai:// belongs to the app this one replaces for as long as people have both.
put CFBundleURLTypes array
put CFBundleURLTypes:0 dict
put CFBundleURLTypes:0:CFBundleURLName string ai.kontinue.native
put CFBundleURLTypes:0:CFBundleURLSchemes array
put CFBundleURLTypes:0:CFBundleURLSchemes:0 string "${KONTINUE_SCHEME:-kontinueai-native}"
printf 'APPL????' > "$new/Contents/PkgInfo"
codesign --force --sign - "$new" 2>/dev/null

# The last one steps aside only once the new one is complete.
if [ -e "$app" ]; then rm -rf "$app"; fi
mv "$new" "$app"
echo "$(pwd)/$app"
