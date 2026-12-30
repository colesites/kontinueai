#!/bin/bash
# release.sh <folder>: adds the files of package/build.sh to the draft release of
# this version, and writes its latest.json, which installed copies ask for.
# Systems can come one after another: the list holds whatever the draft has.
# Publishing the draft on GitHub is what ships it. Needs gh, jq and GH_TOKEN.
set -euo pipefail
[ -n "$(ls "$1" 2>/dev/null)" ] || { echo "::error::No system was built, so there is nothing to release."; exit 1; }
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag="desktop-v$version"
repo=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}

state=$(gh release view "$tag" --repo "$repo" --json isDraft -q .isDraft 2>/dev/null || echo missing)
if [ "$state" = false ]; then
    echo "$tag is already published. Raise the version in Cargo.toml, or installed copies never see an update." >&2
    exit 1
fi
[ "$state" = true ] || gh release create "$tag" --repo "$repo" --draft --target "${GITHUB_SHA:-main}" --title "Kontinue AI $version" \
    --notes "Download the installer for your computer below. Installed copies update themselves."
gh release upload "$tag" --repo "$repo" --clobber "$folder"/*

signed=$(mktemp -d)
trap 'rm -rf "$signed"' EXIT
gh release download "$tag" --repo "$repo" --pattern '*.sig' --dir "$signed" 2>/dev/null || { echo "Nothing here is signed, so there is no latest.json."; exit 0; }
list=$(jq -n --arg version "$version" --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    '{version: $version, notes: "Download the installer for your computer below. Installed copies update themselves.", pub_date: $date, platforms: {}}')
for file in "$signed"/*.sig; do
    name=$(basename "$file" .sig)
    # Copies up to 0.2 look for the kind of installer they came from first.
    case "$name" in
    *_aarch64.app.tar.gz) for_whom="darwin-aarch64 darwin-aarch64-app" ;;
    *_x64.app.tar.gz) for_whom="darwin-x86_64 darwin-x86_64-app" ;;
    *-setup.exe) for_whom="windows-x86_64 windows-x86_64-nsis" ;;
    *.AppImage) for_whom="linux-x86_64 linux-x86_64-appimage" ;;
    *.deb) for_whom="linux-x86_64-deb" ;;
    *.rpm) for_whom="linux-x86_64-rpm" ;;
    *) continue ;;
    esac
    for who in $for_whom; do
        list=$(jq --arg who "$who" --arg url "https://github.com/$repo/releases/download/$tag/$name" --rawfile signature "$file" \
            '.platforms[$who] = {signature: ($signature | rtrimstr("\n")), url: $url}' <<< "$list")
    done
done
echo "$list" > "$signed/latest.json"
gh release upload "$tag" --repo "$repo" --clobber "$signed/latest.json"
jq -r '"\(.version): \(.platforms | keys | join(", "))"' "$signed/latest.json"
