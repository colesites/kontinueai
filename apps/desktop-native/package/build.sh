#!/bin/bash
# Builds what people download for the system this runs on, into target/ship:
#   Mac      Kontinue.AI_<version>_universal.dmg, Kontinue.AI_universal.app.tar.gz
#   Windows  Kontinue.AI_<version>_x64-setup.exe
#   Linux    Kontinue.AI_<version>_amd64.AppImage and .deb, Kontinue.AI-<version>-1.x86_64.rpm
# The website and installed copies look for these names.
#
# Needs cargo-packager 0.11 (cargo install cargo-packager --locked), for the
# signatures and for Windows and Linux; and on Linux rpmbuild.
# With KONTINUE_SIGNING_KEY (and KONTINUE_SIGNING_KEY_PASSWORD) each file that
# updates an installed copy gets a .sig beside it; without, nobody's copy takes it.
# For the names Apple's certificate goes by, see mac.sh.
#
#   package/build.sh          everything
#   package/build.sh --quick  Mac: this computer's chip only
#   KONTINUE_BUILT=<program>  pack this one, build nothing
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ship=target/ship
rm -rf "$ship"
mkdir -p "$ship"
pack() { cargo packager --release --packages kontinue-desktop --out-dir "$ship/made" "$@"; }

# The program goes by the name it had up to 0.2: shortcuts and running copies look for that.
case "$(uname -s)" in
Darwin)
    if [ -n "${KONTINUE_BUILT:-}" ]; then
        program=$KONTINUE_BUILT
    elif [ "${1:-}" = "--quick" ]; then
        cargo build --release --locked
        program=target/release/kontinue-desktop
    else
        for chip in aarch64 x86_64; do cargo build --release --locked --target "$chip-apple-darwin"; done
        program=target/kontinue-universal
        lipo -create -output "$program" target/{aarch64,x86_64}-apple-darwin/release/kontinue-desktop
    fi
    package/mac.sh "$program" "$ship/made"
    COPYFILE_DISABLE=1 tar -C "$ship/made" -czf "$ship/Kontinue.AI_universal.app.tar.gz" "Kontinue AI.app"
    mv "$ship"/made/*.dmg "$ship/"
    ;;
Linux)
    [ -n "${KONTINUE_BUILT:-}" ] || cargo build --release --locked
    export APPIMAGE_EXTRACT_AND_RUN=1 # The tools are AppImages, and not every machine has FUSE.
    install -D "${KONTINUE_BUILT:-target/release/kontinue-desktop}" "$ship/made/program/kontinue-ai"
    pack --formats deb,appimage
    mv "$ship"/made/*.deb "$ship/Kontinue.AI_${version}_amd64.deb"
    mv "$ship"/made/*.AppImage "$ship/Kontinue.AI_${version}_amd64.AppImage"
    package/rpm.sh "$ship/Kontinue.AI_${version}_amd64.deb" "$version" "$ship/Kontinue.AI-${version}-1.x86_64.rpm"
    ;;
*)
    [ -n "${KONTINUE_BUILT:-}" ] || cargo build --release --locked
    mkdir -p "$ship/made/program"
    cp "${KONTINUE_BUILT:-target/release/kontinue-desktop.exe}" "$ship/made/program/kontinue-ai.exe"
    pack --formats nsis
    mv "$ship"/made/*-setup.exe "$ship/Kontinue.AI_${version}_x64-setup.exe"
    ;;
esac
rm -rf "$ship/made"

if [ -n "${KONTINUE_SIGNING_KEY:-}" ]; then
    for file in "$ship"/*; do
        case "$file" in *.dmg) continue ;; esac
        cargo packager signer sign --private-key "$KONTINUE_SIGNING_KEY" --password "${KONTINUE_SIGNING_KEY_PASSWORD:-}" "$file" >/dev/null
    done
else
    echo "No signing key: these can be installed, but they don't update a copy that is installed."
fi
ls -lh "$ship"
