#!/bin/bash
# mac.sh <program> <folder>: puts the program in "Kontinue AI.app" and that in a
# disk image, both in the folder. Name, id and link are those of the versions up
# to 0.2, so this takes their place.
#
# APPLE_SIGNING_IDENTITY signs it for others, with the certificate in
# APPLE_CERTIFICATE (base64 .p12) and APPLE_CERTIFICATE_PASSWORD when it isn't in a
# keychain yet. APPLE_ID, APPLE_PASSWORD and APPLE_TEAM_ID have Apple check it.
# Without them macOS warns the first time someone opens it.
set -euo pipefail
program=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="$out/Kontinue AI.app"
case "$(lipo -archs "$program")" in
arm64) chip=aarch64 ;;
x86_64) chip=x64 ;;
*) echo "$program is for more than one chip, or none of a Mac." >&2; exit 1 ;;
esac
image="$out/Kontinue.AI_${version}_$chip.dmg"
work=$(mktemp -d)
keys=$work/build.keychain
tidy() { security delete-keychain "$keys" 2>/dev/null || true; rm -rf "$work"; }
trap tidy EXIT

rm -rf "$app" "$image"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/kontinue-ai"
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cp Info.plist "$app/Contents/Info.plist"
put() { /usr/libexec/PlistBuddy -c "Add :$1 $2 ${3:-}" "$app/Contents/Info.plist"; }
put CFBundleName string "Kontinue AI"
put CFBundleDisplayName string "Kontinue AI"
put CFBundleIdentifier string ai.kontinue.desktop
put CFBundleExecutable string kontinue-ai
put CFBundleIconFile string icon
put CFBundlePackageType string APPL
put CFBundleShortVersionString string "$version"
put CFBundleVersion string "$version"
put LSMinimumSystemVersion string 11.0
put LSApplicationCategoryType string public.app-category.developer-tools
put NSHighResolutionCapable bool true
put CFBundleURLTypes array
put CFBundleURLTypes:0 dict
put CFBundleURLTypes:0:CFBundleURLName string ai.kontinue.desktop
put CFBundleURLTypes:0:CFBundleURLSchemes array
put CFBundleURLTypes:0:CFBundleURLSchemes:0 string kontinueai
printf 'APPL????' > "$app/Contents/PkgInfo"

if [ -n "${APPLE_CERTIFICATE:-}" ]; then
    # A keychain that exists for this build only.
    secret=$(uuidgen)
    printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$work/certificate.p12"
    security create-keychain -p "$secret" "$keys"
    security set-keychain-settings -lut 3600 "$keys"
    security unlock-keychain -p "$secret" "$keys"
    security import "$work/certificate.p12" -k "$keys" -P "${APPLE_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign
    security set-key-partition-list -S apple-tool:,apple: -s -k "$secret" "$keys" >/dev/null
    # Beside the keychains that are there, or codesign doesn't find it.
    security list-keychains -d user -s "$keys" $(security list-keychains -d user | tr -d '"')
fi
sign() { codesign --force "$@"; }
if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
    sign --sign "$APPLE_SIGNING_IDENTITY" --options runtime --timestamp --entitlements package/Entitlements.plist "$app"
else
    # It needs some signature that fits, or an Apple chip won't start it.
    sign --sign - "$app"
fi
codesign --verify --strict "$app"

notarise() { xcrun notarytool submit "$1" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait; }
if [ -n "${APPLE_SIGNING_IDENTITY:-}" ] && [ -n "${APPLE_ID:-}" ]; then
    ditto -c -k --keepParent "$app" "$work/app.zip"
    notarise "$work/app.zip"
    xcrun stapler staple "$app"
fi

mkdir "$work/image"
cp -R "$app" "$work/image/"
ln -s /Applications "$work/image/Applications"
hdiutil create -quiet -volname "Kontinue AI" -srcfolder "$work/image" -format UDZO -ov "$image"
if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then sign --sign "$APPLE_SIGNING_IDENTITY" --timestamp "$image"; fi
