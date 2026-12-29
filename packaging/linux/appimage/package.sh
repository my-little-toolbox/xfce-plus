#!/bin/sh
# Builds xfce-plus and packs it in
# target/package/xfce-plus-<version>-linux-<arch>.AppImage, for the architecture
# of this machine. Only needs Docker.
#
#   packaging/linux/appimage/package.sh
#
# A container gives a file that also runs on distributions older than this one
# (see Dockerfile). Its cache is in target/appimage.
set -eu

[ $# -eq 0 ] || { echo "Usage: $0" >&2; exit 2; }

packaging_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root_dir=$(CDPATH= cd -- "$packaging_dir/../../.." && pwd)
command -v docker >/dev/null 2>&1 || { echo "Docker is required: command not found." >&2; exit 1; }

image=xfce-plus-appimage
docker build -t "$image" "$packaging_dir"

# Created here, or Docker would create them as root.
mkdir -p "$root_dir/target/appimage" "$root_dir/target/package"
docker run --rm --user "$(id -u):$(id -g)" \
    -v "$root_dir:/src:ro" \
    -v "$root_dir/target/appimage:/build" \
    -v "$root_dir/target/package:/package" \
    "$image" /src/packaging/linux/appimage/build.sh
