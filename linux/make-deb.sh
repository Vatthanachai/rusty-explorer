#!/bin/bash
# Packs the built Linux app as a .deb for Ubuntu 24.04, Debian 13 and later.
# Usage: linux/make-deb.sh <program> <version> <output.deb>      (needs dpkg-dev)
set -euo pipefail
program=$(realpath "$1") version=$2 out=$(realpath -m "$3")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
chmod 755 "$work"
root="$work/debian/rusty-explorer"
install -D -m 755 "$program" "$root/usr/bin/rusty-explorer"
install -D -m 644 linux/rusty-explorer.desktop "$root/usr/share/applications/rusty-explorer.desktop"
# Without its MimeType: on a desktop that names no default of its own (Xfce with Thunar on Debian) the folder program is the first
# by name, and installing the package made it ours. `xdg-mime default rusty-explorer.desktop inode/directory` still makes it so.
sed -i '/^MimeType=/d' "$root/usr/share/applications/rusty-explorer.desktop"
install -D -m 644 crates/rf-app/assets/rusty-explorer.png "$root/usr/share/icons/hicolor/256x256/apps/rusty-explorer.png"
install -D -m 644 LICENSE "$root/usr/share/doc/rusty-explorer/copyright"
find "$root" -type d -exec chmod 755 {} +

# What the program is linked with, by the packages of the system it was built on (the glibc's version included)
arch=$(dpkg --print-architecture)
printf 'Source: rusty-explorer\n\nPackage: rusty-explorer\nArchitecture: %s\n' "$arch" > "$work/debian/control"
linked=$(cd "$work" && dpkg-shlibdeps -O debian/rusty-explorer/usr/bin/rusty-explorer | sed -n 's/^shlibs:Depends=//p')
[ -n "$linked" ] || { echo "dpkg-shlibdeps found no libraries" >&2; exit 1; }

# What it opens while it runs, and so is not in that list: Vulkan and Wayland to draw; sound, network shares, PDF pictures and
# video conversion are left out by the app when their package is missing.
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: rusty-explorer
Version: ${version/-/\~}
Architecture: $arch
Maintainer: Rusty Explorer <https://github.com/Vatthanachai/rusty-explorer>
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Depends: $linked, libvulkan1, libwayland-client0, libwayland-egl1, libegl1
Recommends: mesa-vulkan-drivers | vulkan-driver, gvfs-backends, libglib2.0-bin, libpulse0, poppler-utils
Suggests: ffmpeg
Section: utils
Priority: optional
Homepage: https://github.com/Vatthanachai/rusty-explorer
Description: file manager that never freezes
 Tabs, two panes, previews, archives, network shares and a fast search,
 written in Rust and drawn by the graphics card.
EOF
(cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$root/DEBIAN/md5sums"
chmod 644 "$root/DEBIAN/"*

# (one time for every file, that of the commit, so the package says nothing of the machine it was made on)
[ -n "${SOURCE_DATE_EPOCH:-}" ] || SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH
mkdir -p "$(dirname "$out")"
dpkg-deb --root-owner-group -Zxz --build "$root" "$out"
