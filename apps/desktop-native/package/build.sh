#!/bin/bash
# Builds what people download for the system this runs on, into target/ship:
#   Mac      Kontinue.AI_<version>_aarch64.dmg and Kontinue.AI_aarch64.app.tar.gz for
#            Apple silicon, the same with x64 for Intel
#   Windows  Kontinue.AI_<version>_x64-setup.exe
#   Linux    Kontinue.AI_<version>_amd64.AppImage and .deb, Kontinue.AI-<version>-1.x86_64.rpm
# The website and installed copies look for these names.
#
# Needs cargo-packager 0.11 (cargo install cargo-packager --locked) for Windows
# and Linux; and on Linux rpmbuild.
# With KONTINUE_SIGNING_KEY (and KONTINUE_SIGNING_KEY_PASSWORD) each file that
# updates an installed copy gets a .sig beside it; without, nobody's copy takes it.
# For the names Apple's certificate goes by, see mac.sh.
#
#   package/build.sh                  everything
#   package/build.sh aarch64|x86_64   Mac: for this chip only
#   package/build.sh --quick          Mac: for the chip of this computer
#   KONTINUE_BUILT=<program>          pack this one, build nothing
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
    made() {
        package/mac.sh "$1" "$ship/made"
        # The chip is read from the program, so a file can't have the wrong name.
        chip=$(basename "$ship"/made/*.dmg .dmg)
        COPYFILE_DISABLE=1 tar -C "$ship/made" -czf "$ship/Kontinue.AI_${chip##*_}.app.tar.gz" "Kontinue AI.app"
        mv "$ship"/made/*.dmg "$ship/"
    }
    if [ -n "${KONTINUE_BUILT:-}" ]; then
        made "$KONTINUE_BUILT"
    elif [ "${1:-}" = "--quick" ]; then
        cargo build --release --locked
        made target/release/kontinue-desktop
    else
        for one in ${1:-aarch64 x86_64}; do
            cargo build --release --locked --target "$one-apple-darwin"
            made "target/$one-apple-darwin/release/kontinue-desktop"
        done
    fi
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
    updates=()
    for file in "$ship"/*; do
        case "$file" in *.dmg) ;; *) updates+=("$file") ;; esac
    done
    cargo run --release --locked --quiet -p kontinue-sign -- "${updates[@]}"
else
    echo "No signing key: these can be installed, but they don't update a copy that is installed."
fi
ls -lh "$ship"
