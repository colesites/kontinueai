#!/bin/bash
# rpm.sh <deb> <version> <rpm>: the same files as the .deb, for Fedora and openSUSE.
set -euo pipefail
deb=$(realpath "$1") version=$2 out=$(realpath -m "$3")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dpkg-deb -x "$deb" "$work/files"
# rpm knows a try before a version by its ~, and needs no dash there.
cat > "$work/app.spec" <<SPEC
Name: kontinue-ai
Version: ${version//-/\~}
Release: 1
Summary: Kontinue AI for Linux
License: Proprietary
URL: https://www.kontinueai.com
AutoReqProv: no
Requires: webkit2gtk4.1, gtk3, fontconfig, libxkbcommon, libxkbcommon-x11, alsa-lib, dbus-libs, gstreamer1, gstreamer1-plugins-base, gstreamer1-plugins-good
Recommends: gstreamer1-plugin-openh264, gstreamer1-plugin-libav
%description
Chat with every model, and run coding agents side by side.
%install
cp -a "$work/files/." %{buildroot}/
%files
$(cd "$work/files" && find . -type f -o -type l | sed 's|^\.|"|; s|$|"|')
SPEC
rpmbuild -bb --quiet --target x86_64 --define "_topdir $work/rpm" --define "_binary_payload w19T0.zstdio" --define "__strip /bin/true" --define "_build_id_links none" "$work/app.spec"
mv "$work"/rpm/RPMS/x86_64/*.rpm "$out"
