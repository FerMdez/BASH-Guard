#!/usr/bin/env bash
# =============================================================================
#  Builds bash-guard-archive-keyring_<version>_all.deb: the OpenPGP keyring
#  that APT uses to verify the bash-guard repository.
#
#  Usage:  scripts/build-keyring-deb.sh [<keyring.asc>]
#          (default: packaging/keyrings/bash-guard-archive-keyring.asc)
#  Output: dist/bash-guard-archive-keyring_<version>_all.deb
#
#  The package version is derived from the keyring itself
#  (YYYY.MM.DD of the newest key/subkey/signature) unless KEYRING_VERSION is
#  set, so it only changes -- and APT only upgrades it -- when the keys change
#  (new key, extended expiry date, revocation...). This is how a key rotation
#  reaches every user through a normal "apt upgrade".
#
#  Requirements: gpg, dpkg-deb, gzip.
# =============================================================================
set -euo pipefail

cd "$(dirname "$0")/.."

NAME=bash-guard-archive-keyring
SRC=${1:-packaging/keyrings/bash-guard-archive-keyring.asc}
MAINTAINER=${DEB_MAINTAINER:-"Fernando Méndez Torrubiano <45081533+FerMdez@users.noreply.github.com>"}
HOMEPAGE=$(tr -d '\r' < Cargo.toml | sed -n '/^\[package\]/,/^\[/s/^homepage *= *"\(.*\)"/\1/p' | head -1)

[[ -s $SRC ]] || { echo "keyring not found: $SRC" >&2; exit 1; }
command -v gpg >/dev/null 2>&1 || { echo "gpg is required" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GNUPGHOME=$tmp/gnupg
install -d -m 700 "$GNUPGHOME"

# Only PUBLIC key material is accepted.
if grep -q 'PRIVATE KEY' "$SRC"; then
  echo "ERROR: $SRC contains PRIVATE key material. Only export public keys there!" >&2
  exit 1
fi
gpg --batch --quiet --import "$SRC" 2>/dev/null
fprs=$(gpg --batch --with-colons --list-keys | awk -F: '$1 == "pub" { w = 1; next } w && $1 == "fpr" { print $10; w = 0 }')
[[ -n $fprs ]] || { echo "no public keys in $SRC" >&2; exit 1; }

# Version = date of the newest self-signature / key creation in the keyring.
newest=$(gpg --batch --with-colons --fixed-list-mode --list-sigs | awk -F: '($1 == "pub" || $1 == "sub" || $1 == "sig") && $6 ~ /^[0-9]+$/ && $6 > m { m = $6 } END { print m + 0 }')
VERSION=${KEYRING_VERSION:-$(date -u -d "@$newest" +%Y.%m.%d)}
# Timestamps derive from the keyring ONLY: the same keys always produce a
# byte-identical package (the APT repository refuses to replace a published
# file with a different one).
SOURCE_DATE_EPOCH=$newest
export SOURCE_DATE_EPOCH     # also used by dpkg-deb for the ar/tar timestamps

PKG=$tmp/pkg
install -d "$PKG/DEBIAN" "$PKG/usr/share/keyrings" "$PKG/usr/share/doc/$NAME"
gpg --batch --export > "$PKG/usr/share/keyrings/$NAME.gpg"
chmod 0644 "$PKG/usr/share/keyrings/$NAME.gpg"

{
  echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
  echo "Upstream-Name: $NAME"
  echo "Source: $HOMEPAGE"
  echo ""
  echo "Files: *"
  echo "Copyright: $(date -u -d "@$SOURCE_DATE_EPOCH" +%Y) Fernando Méndez Torrubiano"
  echo "License: GPL-3"
  echo " This program is free software: you can redistribute it and/or modify"
  echo " it under the terms of the GNU General Public License as published by"
  echo " the Free Software Foundation, version 3."
  echo " ."
  echo " On Debian systems, the complete text of the GNU General Public"
  echo " License version 3 can be found in \"/usr/share/common-licenses/GPL-3\"."
} > "$PKG/usr/share/doc/$NAME/copyright"
{
  echo "$NAME ($VERSION) stable; urgency=medium"
  echo ""
  echo "  * Keyring of the bash-guard APT repository. Keys:"
  while IFS= read -r f; do
    exp=$(gpg --batch --with-colons --fixed-list-mode --list-keys "$f" | awk -F: '$1 == "pub" { print $7; exit }')
    echo "    - $f (expires: $( [[ -n $exp ]] && date -u -d "@$exp" +%F || echo never))"
  done <<< "$fprs"
  echo ""
  echo " -- $MAINTAINER  $(LC_ALL=C date -u -R -d "@$SOURCE_DATE_EPOCH")"
} | gzip -9n > "$PKG/usr/share/doc/$NAME/changelog.Debian.gz"
chmod 0644 "$PKG/usr/share/doc/$NAME/"*

find "$PKG" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
cat > "$PKG/DEBIAN/control" <<EOF
Package: $NAME
Version: $VERSION
Architecture: all
Multi-Arch: foreign
Maintainer: $MAINTAINER
Installed-Size: $(du -sk --exclude=DEBIAN "$PKG" | cut -f1)
Section: misc
Priority: optional
Homepage: $HOMEPAGE
Description: OpenPGP keyring of the bash-guard APT repository
 This package contains the public key(s) used to sign the bash-guard APT
 repository, installed as /usr/share/keyrings/$NAME.gpg and referenced by
 the "signed-by" option of /etc/apt/sources.list.d/bash-guard.sources.
 .
 Keeping it installed lets APT receive key extensions and rotations
 automatically.
EOF
(cd "$PKG" && find . -type f ! -path './DEBIAN/*' -printf '%P\n' | LC_ALL=C sort | tr '\n' '\0' | xargs -0r md5sum) > "$PKG/DEBIAN/md5sums"
chmod 0644 "$PKG/DEBIAN/control" "$PKG/DEBIAN/md5sums"
touch -h -d "@$SOURCE_DATE_EPOCH" "$PKG/DEBIAN" "$PKG/DEBIAN"/*

mkdir -p dist
OUT=dist/${NAME}_${VERSION}_all.deb
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$OUT" >/dev/null
echo "==> $OUT ($(wc -l <<< "$fprs") key(s))"
