#!/usr/bin/env bash
# Cross-build the Windows package from Linux. Requires zig, cargo-zigbuild,
# 7z, curl, llvm-windres and llvm-ar in PATH.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target=x86_64-pc-windows-gnu
mpv_release=20261111
mpv_commit=bcde6b93cc
mpv_archive="mpv-dev-x86_64-${mpv_release}-git-${mpv_commit}.7z"
mpv_url="https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/${mpv_release}/${mpv_archive}"
mpv_sha=273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452

cache=${CERIUM_MPV_CACHE:-"$root/target/windows-deps"}
mpv_dir="$cache/mpv"
stage="$root/dist/cerium-${version}-windows-x64"

for tool in zig cargo 7z curl llvm-windres llvm-ar; do
    command -v "$tool" >/dev/null || {
        echo "missing $tool; install it or add it to PATH" >&2
        exit 1
    }
done
cargo zigbuild --help >/dev/null 2>&1 || {
    echo "missing cargo-zigbuild; run: cargo install cargo-zigbuild --locked" >&2
    exit 1
}

mkdir -p "$cache"
if [ ! -f "$cache/$mpv_archive" ]; then
    echo "downloading $mpv_archive"
    curl -L --fail --retry 3 -o "$cache/$mpv_archive.part" "$mpv_url"
    mv "$cache/$mpv_archive.part" "$cache/$mpv_archive"
fi
echo "$mpv_sha  $cache/$mpv_archive" | sha256sum -c -

rm -rf "$mpv_dir"
7z x -y -o"$mpv_dir" "$cache/$mpv_archive" >/dev/null
# Zig's linker looks for libmpv.a; the archive ships the MinGW libmpv.dll.a.
cp "$mpv_dir/libmpv.dll.a" "$mpv_dir/libmpv.a"

# winresource needs an RC compiler and archiver; the MinGW-prefixed ones are
# not present on this host, but LLVM's are.
export WINDRES=llvm-windres
export AR=llvm-ar
export RUSTFLAGS="-L native=$mpv_dir ${RUSTFLAGS:-}"

cargo zigbuild --locked --release --target "$target" --bin cerium

rm -rf "$stage"
mkdir -p "$stage"
cp "target/$target/release/cerium.exe" "$stage/"
cp "$mpv_dir/libmpv-2.dll" "$stage/"
cp LICENSE NOTICE "$stage/"
cp packaging/windows/THIRD-PARTY.txt "$stage/"

rm -f "$root/dist/cerium-${version}-windows-x64.zip"
(cd "$root/dist" && 7z a -tzip -mx=5 "cerium-${version}-windows-x64.zip" \
    "cerium-${version}-windows-x64" >/dev/null)

if command -v makensis >/dev/null && [ "${1:-}" != "--no-installer" ]; then
    makensis \
        -DAPP_VERSION="$version" \
        -DSOURCE_DIR="$stage" \
        -DOUT_FILE="$root/dist/cerium-${version}-windows-x64-setup.exe" \
        -DICON_FILE="$root/packaging/windows/cerium.ico" \
        "$root/packaging/windows/cerium.nsi"
fi

echo "portable: $root/dist/cerium-${version}-windows-x64.zip"
if [ -f "$root/dist/cerium-${version}-windows-x64-setup.exe" ]; then
    echo "installer: $root/dist/cerium-${version}-windows-x64-setup.exe"
fi
