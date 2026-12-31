#!/bin/sh
# Install or uninstall Cerium's binary, desktop entry, icons and AppStream
# metadata on Linux.
#
#   ./packaging/linux/install.sh            install (default)
#   ./packaging/linux/install.sh uninstall  remove exactly what install added
#
# Environment:
#   PREFIX   install prefix (default: /usr/local; use "$HOME/.local" for a
#            per-user install that in-app updates can replace in place)
#   DESTDIR  staging root prepended to PREFIX, for packagers (default: empty)
#   BIN      path to the cerium binary to install (default: the first of
#            target/release/cerium and ./cerium found in the tree this
#            script lives in, then ./target/release/cerium and ./cerium in
#            the current directory)
set -eu

PREFIX=${PREFIX:-/usr/local}
DESTDIR=${DESTDIR:-}
BIN=${BIN:-}

# Strip one trailing slash so paths do not double up; "/" becomes empty.
PREFIX=${PREFIX%/}
DESTDIR=${DESTDIR%/}

case $PREFIX in
/* | '') ;;
*)
    echo "install.sh: PREFIX must be an absolute path (got: $PREFIX)" >&2
    exit 1
    ;;
esac
case $DESTDIR in
/* | '') ;;
*)
    echo "install.sh: DESTDIR must be an absolute path (got: $DESTDIR)" >&2
    exit 1
    ;;
esac

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# packaging/linux/install.sh lives two levels below the tree root, which is
# a source checkout or an extracted release archive.
tree_root=$(CDPATH= cd -- "$script_dir/../.." && pwd)

dest=$DESTDIR$PREFIX
icon_sizes="16 24 32 48 64 128 256 512"

usage() {
    echo "usage: $0 [install|uninstall]"
    echo "environment: PREFIX (default /usr/local), DESTDIR, BIN"
}

install_file() {
    # install_file MODE SOURCE TARGET
    echo "install -m $1 $2 -> $3"
    install -D -m "$1" "$2" "$3"
}

remove_file() {
    echo "rm -f $1"
    rm -f "$1"
}

do_install() {
    if [ -z "$BIN" ]; then
        for candidate in \
            "$tree_root/target/release/cerium" \
            "$tree_root/cerium" \
            "./target/release/cerium" \
            "./cerium"; do
            if [ -f "$candidate" ]; then
                BIN=$candidate
                break
            fi
        done
    fi
    if [ -z "$BIN" ] || [ ! -f "$BIN" ]; then
        echo "install.sh: no cerium binary found." >&2
        echo "Build it first (cargo build --release), extract a release" >&2
        echo "archive, or point BIN at the binary: BIN=/path/to/cerium $0" >&2
        exit 1
    fi
    for size in $icon_sizes; do
        if [ ! -f "$tree_root/assets/icons/cerium-$size.png" ]; then
            echo "install.sh: missing icon assets/icons/cerium-$size.png" >&2
            echo "Run this script from a full source checkout or release archive." >&2
            exit 1
        fi
    done

    install_file 755 "$BIN" "$dest/bin/cerium"
    install_file 644 "$script_dir/cerium.desktop" \
        "$dest/share/applications/cerium.desktop"
    for size in $icon_sizes; do
        install_file 644 "$tree_root/assets/icons/cerium-$size.png" \
            "$dest/share/icons/hicolor/${size}x${size}/apps/cerium.png"
    done
    install_file 644 "$script_dir/org.cerium.Cerium.metainfo.xml" \
        "$dest/share/metainfo/org.cerium.Cerium.metainfo.xml"
    echo "Cerium installed under ${dest:-/}."
    echo "Make sure $PREFIX/bin is on PATH so the desktop entry can launch it."
}

do_uninstall() {
    remove_file "$dest/bin/cerium"
    remove_file "$dest/share/applications/cerium.desktop"
    for size in $icon_sizes; do
        remove_file "$dest/share/icons/hicolor/${size}x${size}/apps/cerium.png"
    done
    remove_file "$dest/share/metainfo/org.cerium.Cerium.metainfo.xml"
    echo "Cerium removed from ${dest:-/} (settings and state were left alone)."
}

case ${1:-install} in
install)
    do_install
    ;;
uninstall)
    do_uninstall
    ;;
-h | --help | help)
    usage
    ;;
*)
    usage >&2
    exit 2
    ;;
esac
