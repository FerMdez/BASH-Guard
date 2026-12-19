#!/usr/bin/env bash
# =============================================================================
#  Builds the Debian binary package of bash-guard with dpkg-deb.
#
#  Usage:   scripts/build-deb.sh [--no-build] [--arch <deb-arch>[,<deb-arch>...]|all]
#                                [--target <rust-target>]
#  Output:  dist/bash-guard_<version>-<revision>_<arch>.deb
#
#  Supported architectures: amd64 (x86_64) and arm64 (aarch64); armhf, i386
#  and riscv64 on a best-effort basis. "--arch all" builds amd64 and arm64.
#  (bash-guard ships a compiled binary, so it is architecture-specific; the
#  APT repository keyring is the separate "Architecture: all" package built
#  by scripts/build-keyring-deb.sh.)
#  The Rust target is derived from --arch (and vice versa). When the target
#  differs from the host, the cross linker <triple>-gcc is configured
#  automatically (install it with: sudo apt install gcc-aarch64-linux-gnu).
#
#  Environment:
#    DEB_REVISION      Debian revision (default: 1)
#    DEB_MAINTAINER    "Name <email>" for the Maintainer field
#    DEB_DISTRIBUTION  distribution written in changelog.Debian (default: stable)
#    BG_STRICT=1       release mode: missing tools or licence texts are errors
#    SOURCE_DATE_EPOCH reproducible timestamps (default: last git commit)
#
#  Requirements: cargo, dpkg-deb, gzip, readelf (binutils);
#                jq for the full copyright file.
# =============================================================================
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD

BUILD=1
TARGET=""
ARCH=""
while [[ $# -gt 0 ]]; do
  case $1 in
    --no-build) BUILD=0 ;;
    --target) TARGET=${2:?--target needs a value}; shift ;;
    --arch) ARCH=${2:?--arch needs a value}; shift ;;
    -h|--help) sed -n '2,27p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

STRICT=${BG_STRICT:-0}
warn_or_die() {
  if [[ $STRICT == 1 ]]; then
    echo "ERROR: $*" >&2
    exit 1
  fi
  echo "WARNING: $*" >&2
}

# --- Architecture helpers ----------------------------------------------------

# Debian architecture -> Rust target triple.
deb_to_target() {
  case $1 in
    amd64)   echo x86_64-unknown-linux-gnu ;;
    arm64)   echo aarch64-unknown-linux-gnu ;;
    armhf)   echo armv7-unknown-linux-gnueabihf ;;
    i386)    echo i686-unknown-linux-gnu ;;
    riscv64) echo riscv64gc-unknown-linux-gnu ;;
    *) return 1 ;;
  esac
}

# Rust target triple / uname -m -> Debian architecture.
to_deb_arch() {
  case $1 in
    x86_64*|amd64) echo amd64 ;;
    aarch64*|arm64) echo arm64 ;;
    armv7*|armhf) echo armhf ;;
    i686*|i386) echo i386 ;;
    riscv64*) echo riscv64 ;;
    *) return 1 ;;
  esac
}

# Debian architecture -> "Machine:" field printed by readelf -h.
elf_machine() {
  case $1 in
    amd64)   echo 'X86-64' ;;
    arm64)   echo 'AArch64' ;;
    armhf)   echo 'ARM' ;;
    i386)    echo '80386' ;;
    riscv64) echo 'RISC-V' ;;
  esac
}

HOST_ARCH=$(to_deb_arch "$(uname -m)" || dpkg --print-architecture)

# Multiple architectures: re-run this script once per architecture.
if [[ $ARCH == all ]]; then
  ARCH=amd64,arm64
fi
if [[ $ARCH == *,* ]]; then
  [[ -z $TARGET ]] || { echo "--target cannot be combined with several architectures" >&2; exit 2; }
  IFS=, read -ra archs <<< "$ARCH"
  extra=()
  (( BUILD )) || extra+=(--no-build)
  for a in "${archs[@]}"; do
    "$0" --arch "$a" ${extra[@]+"${extra[@]}"}
  done
  exit 0
fi

# Resolve ARCH <-> TARGET.
if [[ -n $TARGET && -z $ARCH ]]; then
  ARCH=$(to_deb_arch "$TARGET") || { echo "cannot derive the Debian architecture of $TARGET (use --arch)" >&2; exit 2; }
elif [[ -z $ARCH ]]; then
  ARCH=$HOST_ARCH
fi
if [[ -z $TARGET && $ARCH != "$HOST_ARCH" ]]; then
  TARGET=$(deb_to_target "$ARCH") || { echo "unsupported architecture: $ARCH (use --target)" >&2; exit 2; }
fi

# --- Package metadata (single source of truth: Cargo.toml) -------------------

cargo_field() {
  tr -d '\r' < Cargo.toml | sed -n "/^\[package\]/,/^\[/s/^$1 *= *\"\(.*\)\"/\1/p" | head -1
}

NAME=bash-guard
VERSION=$(cargo_field version)
HOMEPAGE=$(cargo_field homepage)
[[ -n $VERSION ]] || { echo "cannot read the version from Cargo.toml" >&2; exit 1; }
# Debian upstream version: a SemVer pre-release such as 1.2.0-rc.1 becomes
# 1.2.0~rc.1 so that it sorts BEFORE the final 1.2.0.
UPSTREAM_VERSION=$(printf '%s' "$VERSION" | sed 's/-/~/')
REVISION=${DEB_REVISION:-1}
DEB_VERSION=$UPSTREAM_VERSION-$REVISION
MAINTAINER=${DEB_MAINTAINER:-"Fernando Méndez Torrubiano <45081533+FerMdez@users.noreply.github.com>"}
DISTRIBUTION=${DEB_DISTRIBUTION:-stable}
COPYRIGHT_HOLDER=${DEB_COPYRIGHT_HOLDER:-"Fernando Méndez Torrubiano"}
CROSS=0
[[ $ARCH != "$HOST_ARCH" ]] && CROSS=1

# Reproducible builds: every timestamp derives from SOURCE_DATE_EPOCH.
if [[ -z ${SOURCE_DATE_EPOCH:-} ]]; then
  SOURCE_DATE_EPOCH=$(git log -1 --format=%ct 2>/dev/null || date +%s)
fi
export SOURCE_DATE_EPOCH
COPYRIGHT_YEAR=$(date -u -d "@$SOURCE_DATE_EPOCH" +%Y)

echo "==> $NAME $DEB_VERSION · architecture: $ARCH${TARGET:+ (target $TARGET)}$( (( CROSS )) && echo ', cross-compiling')"

if (( BUILD )); then
  if [[ -n $TARGET ]] && (( CROSS )); then
    # Configure the cross linker unless the user already did it.
    var=CARGO_TARGET_$(echo "$TARGET" | tr 'a-z-' 'A-Z_')_LINKER
    if [[ -z ${!var:-} ]]; then
      triple=${TARGET/-unknown-/-}            # aarch64-linux-gnu, x86_64-linux-gnu...
      triple=${triple/armv7-/arm-}            # arm-linux-gnueabihf
      triple=${triple/riscv64gc-/riscv64-}    # riscv64-linux-gnu
      if command -v "$triple-gcc" >/dev/null 2>&1; then
        export "$var=$triple-gcc"
        echo "==> linker: $triple-gcc"
      else
        echo "WARNING: $triple-gcc not found; install it (sudo apt install gcc-$triple) or set $var" >&2
      fi
    fi
    if command -v rustup >/dev/null 2>&1; then
      rustup target list --installed 2>/dev/null | grep -qx "$TARGET" \
        || { echo "==> rustup target add $TARGET"; rustup target add "$TARGET"; }
    fi
  fi
  echo "==> cargo build --release --locked ${TARGET:+--target $TARGET}"
  # Note: --message-format=short avoids an ICE in some distro builds of rustc
  # when rendering long diagnostics. It does not change the binary.
  if [[ $STRICT == 1 ]]; then
    cargo build --release --locked ${TARGET:+--target "$TARGET"} --message-format=short
  else
    cargo build --release --locked ${TARGET:+--target "$TARGET"} --message-format=short 2>/dev/null \
      || cargo build --release ${TARGET:+--target "$TARGET"} --message-format=short
  fi
fi
BIN=target/${TARGET:+$TARGET/}release/$NAME
[[ -x $BIN ]] || { echo "binary not found: $BIN" >&2; exit 1; }

# Make sure the binary really is for the package architecture.
if command -v readelf >/dev/null 2>&1; then
  machine=$(readelf -h "$BIN" | sed -n 's/^ *Machine: *//p')
  want=$(elf_machine "$ARCH")
  if [[ -n $want && $machine != *"$want"* ]]; then
    echo "binary $BIN is '$machine', expected '$want' for $ARCH" >&2
    exit 1
  fi
  echo "==> binary: $machine"
else
  warn_or_die "readelf not found (install binutils): the binary architecture is not verified"
fi

PKG=$ROOT/target/deb/${NAME}_${DEB_VERSION}_${ARCH}
rm -rf "$PKG"
install -d "$PKG/DEBIAN"

echo "==> staging files"
install -Dm0755 "$BIN"                                     "$PKG/usr/bin/$NAME"
install -Dm0644 packaging/shell/bash-guard.bash            "$PKG/usr/share/$NAME/bash-guard.bash"
install -Dm0644 packaging/config/config.toml               "$PKG/usr/share/$NAME/config.toml.default"
install -Dm0644 packaging/shell/profile.sh                 "$PKG/etc/profile.d/$NAME.sh"
install -Dm0644 packaging/completion/bash-guard            "$PKG/usr/share/bash-completion/completions/$NAME"
install -Dm0644 packaging/systemd/bash-guard-purge.service "$PKG/usr/lib/systemd/system/bash-guard-purge.service"
install -Dm0644 packaging/systemd/bash-guard-purge.timer   "$PKG/usr/lib/systemd/system/bash-guard-purge.timer"
install -Dm0755 packaging/cron/bash-guard                  "$PKG/etc/cron.daily/$NAME"
install -d "$PKG/etc/$NAME" "$PKG/var/lib/$NAME"
install -d "$PKG/usr/share/man/man1"
gzip -9n -c packaging/man/bash-guard.1 > "$PKG/usr/share/man/man1/$NAME.1.gz"
chmod 0644 "$PKG/usr/share/man/man1/$NAME.1.gz"

# "bashguard": alternative command name, a plain alias of "bash-guard".
# Relative symlinks in the same directory (Debian Policy §10.5); the man page
# and the Bash completion follow the alias as well.
ALIAS=bashguard
ln -s "$NAME"            "$PKG/usr/bin/$ALIAS"
ln -s "$NAME.1.gz"       "$PKG/usr/share/man/man1/$ALIAS.1.gz"
ln -s "$NAME"            "$PKG/usr/share/bash-completion/completions/$ALIAS"

# --- Documentation (Debian Policy §12.7, §12.5) -------------------------------
DOC=$PKG/usr/share/doc/$NAME
install -d "$DOC"
gzip -9n -c README.md > "$DOC/README.md.gz"
if [[ -f CHANGELOG.md ]]; then
  gzip -9n -c CHANGELOG.md > "$DOC/changelog.gz"
fi

# copyright (machine-readable DEP-5), including every Rust crate that is
# statically linked into the binary.
{
  echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
  echo "Upstream-Name: $NAME"
  echo "Upstream-Contact: $MAINTAINER"
  echo "Source: $HOMEPAGE"
  echo ""
  echo "Files: *"
  echo "Copyright: $COPYRIGHT_YEAR $COPYRIGHT_HOLDER"
  echo "License: GPL-3"
  echo ""
} > "$DOC/copyright"
third_party_ok=0
if command -v jq >/dev/null 2>&1; then
  if scripts/third-party-licenses.sh --dep5 ${TARGET:+--target "$TARGET"} >> "$DOC/copyright"; then
    third_party_ok=1
  fi
fi
(( third_party_ok )) || warn_or_die "the copyright file does not list the statically linked Rust crates (needs cargo + jq)"
{
  echo "License: GPL-3"
  echo " This program is free software: you can redistribute it and/or modify"
  echo " it under the terms of the GNU General Public License as published by"
  echo " the Free Software Foundation, version 3."
  echo " ."
  echo " This program is distributed in the hope that it will be useful,"
  echo " but WITHOUT ANY WARRANTY; without even the implied warranty of"
  echo " MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the"
  echo " GNU General Public License for more details."
  echo " ."
  echo " On Debian systems, the complete text of the GNU General Public"
  echo " License version 3 can be found in \"/usr/share/common-licenses/GPL-3\"."
} >> "$DOC/copyright"
chmod 0644 "$DOC/copyright"

# changelog.Debian, generated from the Keep-a-Changelog sections of
# CHANGELOG.md (one entry per released version, lines wrapped at 78 columns).
debian_changelog() {
  awk -v pkg="$NAME" -v rev="$REVISION" -v dist="$DISTRIBUTION" '
    function wrap(text, first, rest,   n, i, w, line, cur, started, words) {
      n = split(text, words, /[ \t]+/); line = first; cur = length(first); started = 0
      for (i = 1; i <= n; i++) {
        w = words[i]; if (w == "") continue
        if (started && cur + 1 + length(w) > 78) { print line; line = rest w; cur = length(line) }
        else if (started) { line = line " " w; cur += 1 + length(w) }
        else { line = line w; cur += length(w) }
        started = 1
      }
      if (started) print line
    }
    function flush() {
      if (item == "") return
      if (heading) wrap(item, "    - ", "      "); else wrap(item, "  * ", "    ")
      item = ""
    }
    function close_entry() {
      flush()
      if (open) { print ""; print "@@TRAILER " date; print "" }
      open = 0
    }
    /^## \[/ {
      close_entry()
      ver = $0; sub(/^## \[/, "", ver); sub(/\].*/, "", ver)
      if (ver == "Unreleased" || ver == "unreleased") { skip = 1; next }
      skip = 0; date = ""
      if (match($0, /[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/)) date = substr($0, RSTART, RLENGTH)
      dv = ver; sub(/-/, "~", dv)
      print pkg " (" dv "-" rev ") " dist "; urgency=medium"; print ""
      open = 1; heading = 0; any = 0
      next
    }
    /^\[[^]]+\]: / { next }
    skip || !open { next }
    /^### / { flush(); h = $0; sub(/^### +/, "", h); print "  * " h ":"; heading = 1; next }
    /^[-*] / { flush(); item = $0; sub(/^[-*] +/, "", item); next }
    /^[ \t]+[^ \t]/ { if (item != "") { t = $0; sub(/^[ \t]+/, "", t); item = item " " t } ; next }
    /^[ \t]*$/ { flush(); next }
    { flush(); item = $0 }
    END { close_entry() }
  ' CHANGELOG.md | {
    # Entries come newest first. Several releases may share the same day in
    # CHANGELOG.md, but Debian requires every entry to be strictly older than
    # the one above it (lintian: latest-changelog-entry-without-new-date), so
    # same-day releases are stamped one minute apart (12:00, 11:59, ...).
    prev_epoch=""
    while IFS= read -r line; do
      if [[ $line == "@@TRAILER "* ]]; then
        d=${line#@@TRAILER }
        if [[ -n $d ]]; then
          epoch=$(LC_ALL=C date -u -d "$d 12:00:00" +%s)
        else
          epoch=$SOURCE_DATE_EPOCH
        fi
        if [[ -n $prev_epoch ]] && (( epoch >= prev_epoch )); then
          epoch=$(( prev_epoch - 60 ))
        fi
        prev_epoch=$epoch
        stamp=$(LC_ALL=C date -u -R -d "@$epoch")
        printf ' -- %s  %s\n' "$MAINTAINER" "$stamp"
      else
        printf '%s\n' "$line"
      fi
    done
  }
}
changelog_text=$(debian_changelog)
if [[ $changelog_text != *"($DEB_VERSION)"* ]]; then
  warn_or_die "CHANGELOG.md has no section for $VERSION: using a minimal changelog.Debian entry"
  changelog_text="$NAME ($DEB_VERSION) $DISTRIBUTION; urgency=medium

  * Upstream release $VERSION.

 -- $MAINTAINER  $(LC_ALL=C date -u -R -d "@$SOURCE_DATE_EPOCH")

$changelog_text"
fi
printf '%s\n' "$changelog_text" | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}' | gzip -9n > "$DOC/changelog.Debian.gz"

# --- Maintainer scripts and conffiles -----------------------------------------

# Configuration files tracked by dpkg (user changes are preserved on upgrade).
# The master configuration /etc/bash-guard/config.toml is generated by
# postinst (with the detected language), so it is NOT a conffile.
cat > "$PKG/DEBIAN/conffiles" <<EOF
/etc/profile.d/$NAME.sh
/etc/cron.daily/$NAME
EOF

for s in postinst prerm postrm; do
  sed '/#DEBHELPER#/d' "packaging/debian/$s" > "$PKG/DEBIAN/$s"
  chmod 0755 "$PKG/DEBIAN/$s"
done

# --- Shared library dependencies ----------------------------------------------

# Exact dependencies computed from the ELF file itself. Used for cross builds
# (dpkg-shlibdeps only works for the host architecture) and as a fallback.
elf_depends() {
  local bin=$1 lib glibc gcc deps
  glibc=$(readelf -W --dyn-syms "$bin" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/^GLIBC_//' | sort -uV | tail -1)
  [[ -n $glibc ]] || { echo "no versioned glibc symbols found in $bin" >&2; return 1; }
  deps="libc6 (>= $glibc)"
  while IFS= read -r lib; do
    case $lib in
      libc.so.6|libm.so.6|libdl.so.2|libpthread.so.0|librt.so.1|libutil.so.1|ld-linux*) ;;
      libgcc_s.so.1)
        gcc=$(readelf -W --dyn-syms "$bin" | grep -o 'GCC_[0-9][0-9.]*' | sed 's/^GCC_//' | sort -uV | tail -1)
        deps+=", libgcc-s1 (>= ${gcc:-3.0})" ;;
      *) echo "unexpected shared library dependency: $lib" >&2; return 1 ;;
    esac
  done < <(readelf -d "$bin" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
  printf '%s\n' "$deps"
}

DEPENDS=""
if command -v dpkg-shlibdeps >/dev/null 2>&1 && (( ! CROSS )); then
  tmpd=$(mktemp -d)
  mkdir -p "$tmpd/debian"
  echo "Source: $NAME" > "$tmpd/debian/control"
  if out=$(cd "$tmpd" && dpkg-shlibdeps -O "$PKG/usr/bin/$NAME" 2>/dev/null); then
    DEPENDS=$(echo "$out" | sed -n 's/^shlibs:Depends=//p')
  fi
  rm -rf "$tmpd"
fi
if [[ -z $DEPENDS ]] && command -v readelf >/dev/null 2>&1; then
  DEPENDS=$(elf_depends "$PKG/usr/bin/$NAME")
fi
if [[ -z $DEPENDS ]]; then
  warn_or_die "could not compute the shared library dependencies"
  DEPENDS="libc6"
fi
echo "==> shared library dependencies: $DEPENDS"

# --- Control file ---------------------------------------------------------------

# Reproducible mtimes for every staged file.
find "$PKG" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +

INSTALLED_SIZE=$(du -sk --exclude=DEBIAN "$PKG" | cut -f1)

cat > "$PKG/DEBIAN/control" <<EOF
Package: $NAME
Version: $DEB_VERSION
Architecture: $ARCH
Maintainer: $MAINTAINER
Installed-Size: $INSTALLED_SIZE
Depends: $DEPENDS, bash (>= 4.4), init-system-helpers (>= 1.54~)
Recommends: bash-completion, $NAME-archive-keyring
Section: admin
Priority: optional
Homepage: $HOMEPAGE
Description: safety net for critical commands typed in Bash
 bash-guard intercepts critical commands typed in interactive Bash sessions
 (rm, firewall and network changes, package removals, service stops, disk
 formatting, reboots, edits of critical configuration...) and, before running
 them, shows what they will do, a simulation of the consequences and a
 confirmation question that defaults to "No".
 .
 Deleted files and directories can be moved to a recycle bin instead, which
 is purged automatically after a configurable number of days (30 by default).
 .
 Designed for production servers and NAS. English and Spanish interface.
EOF

# md5sums of every shipped file except conffiles, whose checksums dpkg keeps
# on its own (same behaviour as dh_md5sums). Used by dpkg --verify / debsums.
(
  cd "$PKG"
  find . -type f ! -path './DEBIAN/*' -printf '%P\n' | LC_ALL=C sort \
    | grep -vxF -f <(sed 's#^/##' DEBIAN/conffiles) \
    | tr '\n' '\0' | xargs -0r md5sum
) > "$PKG/DEBIAN/md5sums"
chmod 0644 "$PKG/DEBIAN/control" "$PKG/DEBIAN/conffiles" "$PKG/DEBIAN/md5sums"
touch -h -d "@$SOURCE_DATE_EPOCH" "$PKG/DEBIAN" "$PKG/DEBIAN"/*

mkdir -p dist
OUT=dist/${NAME}_${DEB_VERSION}_${ARCH}.deb
echo "==> dpkg-deb --build"
dpkg-deb --root-owner-group -Zxz --build "$PKG" "$OUT" >/dev/null
echo "==> $OUT"
dpkg-deb --info "$OUT" | sed -n '/Package:/,/Description:/p'
