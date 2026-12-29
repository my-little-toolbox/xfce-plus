#!/bin/sh
# Second half of package.sh, run in the container: /src is the repository (read
# only), /build the cache, /package the output.
set -eu

export HOME=/build CARGO_HOME=/build/cargo CARGO_TARGET_DIR=/build/target
cd /src
cargo build --release --locked
version=$(cargo pkgid --locked | sed 's/.*[#@]//')
arch=$(uname -m)

app=/build/AppDir
rm -rf "$app"
install -Dm755 "$CARGO_TARGET_DIR/release/xfce-plus" "$app/usr/bin/xfce-plus"
# Copied by the program next to the settings it changes (src/xfce/savers.rs).
install -Dm755 "$CARGO_TARGET_DIR/release/xfce-plus-saver" "$app/usr/bin/xfce-plus-saver"
install -Dm755 packaging/linux/appimage/AppRun "$app/AppRun"
install -Dm644 assets/icons/xfce-plus.svg "$app/usr/share/icons/hicolor/scalable/apps/xfce-plus.svg"
# What file managers and AppImage tools look for. The launcher of the desktop is
# written by the program itself (src/register.rs).
sed -e '/^#/d' -e "\$aX-AppImage-Version=$version" \
    packaging/linux/xfce-plus.desktop >"$app/xfce-plus.desktop"
ln -s usr/share/icons/hicolor/scalable/apps/xfce-plus.svg "$app/xfce-plus.svg"
rsvg-convert -w 256 -h 256 assets/icons/xfce-plus.svg -o "$app/.DirIcon"
install -Dm644 LICENSE "$app/usr/share/licenses/xfce-plus/LICENSE"
python3 packaging/notices.py "$app/usr/share/licenses/xfce-plus"

licenses=/src/packaging/linux/appimage/licenses

# licences PACKAGE: copies the licenses of an AlmaLinux package, and stops
# everything if there is none. Some leave theirs to another package of the same
# sources, or put it in the documentation. libxcb has none: its text comes from
# its sources.
licences() {
    dest="$app/usr/share/licenses/$1"
    case "$1" in
        libxkbcommon-x11) from=libxkbcommon ;;
        libX11-xcb) from=libX11-common ;;
        *) from=$1 ;;
    esac
    if [ -d "$licenses/$1" ]; then
        files=$(ls -d "$licenses/$1"/*)
    else
        files=$(rpm -q --licensefiles "$from")
        [ -n "$files" ] || files=$(rpm -q --docfiles "$from" | grep -E '/(COPYING|LICEN[CS]E)[^/]*$') || true
    fi
    found=
    for file in $files; do
        [ -f "$file" ] || continue
        install -Dm644 "$file" "$dest/${file##*/}"
        found=1
    done
    [ -n "$found" ] || { echo "No license found for package $1: see licences in $0" >&2; exit 1; }
}

# fallback GROUP LIBRARY...: libraries loaded by winit and eframe (dlopen), only
# used where the system lacks one of the group (see AppRun). OpenGL drivers,
# libX11, libxcb, libwayland-client and zlib are always those of the system.
fallback() {
    dir="$app/usr/lib/fallback/$1"
    shift
    mkdir -p "$dir"
    for lib in "$@"; do
        install -m755 "/usr/lib64/$lib" "$dir/"
        package=$(rpm -qf --qf '%{NAME}' "/usr/lib64/$lib")
        licences "$package"
    done
}
# Together: libxkbcommon-x11 depends on the internals of its own libxkbcommon.
fallback xkbcommon libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1
fallback x11-xcb libX11-xcb.so.1
fallback xcursor libXcursor.so.1
fallback xi libXi.so.6
fallback xrender libXrender.so.1
fallback xfixes libXfixes.so.3
fallback xrandr libXrandr.so.2

# The runtime is static: it contains other projects. Its version is in the name
# of the folder: a new one stops everything until its licenses are added.
runtime_licenses="$licenses/runtime-$(cat /opt/appimage-runtime.version)"
[ -d "$runtime_licenses" ] || { echo "No licenses for this AppImage runtime: $runtime_licenses" >&2; exit 1; }
install -Dm644 -t "$app/usr/share/licenses/appimage-runtime" "$runtime_licenses"/*

# An AppImage is the runtime followed by a squashfs image of the folder.
output="/package/xfce-plus-$version-linux-$arch.AppImage"
rm -f /build/app.squashfs
mksquashfs "$app" /build/app.squashfs -root-owned -noappend -comp zstd -no-progress -quiet
cat /opt/appimage-runtime /build/app.squashfs >"$output.part"
chmod 755 "$output.part"
mv -f "$output.part" "$output"
rm /build/app.squashfs
# The package starts, and knows its version.
"$output" --appimage-extract-and-run --version
echo "Package: target/package/${output##*/}"
