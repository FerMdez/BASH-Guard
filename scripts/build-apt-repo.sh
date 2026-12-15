#!/usr/bin/env bash
# =============================================================================
#  Creates (or updates) a signed APT repository from the .deb files in dist/.
#
#  Usage:
#     scripts/build-apt-repo.sh <repo-dir> [gpg-key-id[,gpg-key-id...]]
#
#  The key list may also be given in GPG_KEY_ID / APT_SIGNING_KEYS. Several
#  keys are allowed: Release is then signed by ALL of them, which is how a key
#  rotation is done without breaking existing clients (see the wiki page
#  "Publishing"). An existing <repo-dir> is updated in place: packages that are
#  already in pool/ are kept, so users can still downgrade to older versions.
#
#  Layout produced (flat "stable main" repository):
#     <repo-dir>/pool/main/b/<package>/*.deb
#     <repo-dir>/dists/stable/main/binary-<arch>/{Packages,Packages.gz,Packages.xz,Release}
#     <repo-dir>/dists/stable/{Release,InRelease,Release.gpg}
#     <repo-dir>/bash-guard-archive-keyring.gpg   (binary keyring for clients)
#     <repo-dir>/bash-guard-archive-keyring.asc   (same, ASCII-armoured)
#
#  Environment:
#     DEB_DIR        directory with the new .deb files (default: dist)
#     SUITE (stable) · CODENAME (= SUITE) · ORIGIN (bash-guard) · LABEL
#     KEEP_VERSIONS  number of versions per architecture kept in pool/ (0 = all)
#
#  Requirements: apt-utils (apt-ftparchive), dpkg-dev, gpg, xz-utils.
# =============================================================================
set -euo pipefail

REPO=${1:?usage: $0 <repo-dir> [gpg-key-id[,gpg-key-id...]]}
KEYS=${2:-${APT_SIGNING_KEYS:-${GPG_KEY_ID:-}}}
SUITE=${SUITE:-stable}
CODENAME=${CODENAME:-$SUITE}
COMPONENT=main
ORIGIN=${ORIGIN:-bash-guard}
LABEL=${LABEL:-bash-guard}
KEEP_VERSIONS=${KEEP_VERSIONS:-0}
NAME=bash-guard

cd "$(dirname "$0")/.."
DEB_DIR=${DEB_DIR:-dist}
shopt -s nullglob
debs=("$DEB_DIR"/*.deb)
(( ${#debs[@]} )) || { echo "no .deb files in $DEB_DIR/ (run scripts/build-deb.sh)" >&2; exit 1; }

for f in "${debs[@]}"; do
  pkg=$(dpkg-deb -f "$f" Package)
  POOL=pool/$COMPONENT/${pkg:0:1}/$pkg
  mkdir -p "$REPO/$POOL"
  dest=$REPO/$POOL/$(basename "$f")
  if [[ -e $dest ]] && ! cmp -s "$f" "$dest"; then
    # A published file must never change: APT clients and mirrors cache it by
    # name + hash. Bump DEB_REVISION instead.
    echo "ERROR: $(basename "$f") already exists in the repository with different content." >&2
    echo "       Published packages are immutable; build a new revision (DEB_REVISION=2)." >&2
    exit 1
  fi
  cp -f "$f" "$dest"
done

cd "$REPO"

# Optional retention: keep only the newest KEEP_VERSIONS versions per arch.
if (( KEEP_VERSIONS > 0 )); then
  for dir in pool/"$COMPONENT"/*/*/; do
    for arch in $(for f in "$dir"*.deb; do dpkg-deb -f "$f" Architecture; done | sort -u); do
      mapfile -t old < <(
        for f in "$dir"*_"$arch".deb; do printf '%s\t%s\n' "$(dpkg-deb -f "$f" Version)" "$f"; done \
          | sort -t$'\t' -k1,1V | head -n -"$KEEP_VERSIONS" | cut -f2
      )
      for f in "${old[@]}"; do echo "==> pruning $f"; rm -f "$f"; done
    done
  done
fi

# "Architecture: all" packages (the keyring) are included by apt-ftparchive in
# every binary-<arch>/Packages index, so "all" is not listed as an architecture.
archs=$(for f in pool/"$COMPONENT"/*/*/*.deb; do dpkg-deb -f "$f" Architecture; done | sort -u | grep -vx all | xargs)
[[ -n $archs ]] || { echo "no architecture-specific packages in the repository" >&2; exit 1; }
rm -rf "dists/$SUITE"
for arch in $archs; do
  d=dists/$SUITE/$COMPONENT/binary-$arch
  mkdir -p "$d"
  apt-ftparchive --arch "$arch" packages "pool/$COMPONENT" > "$d/Packages"
  gzip -9nkf "$d/Packages"
  xz -9kf "$d/Packages"
  cat > "$d/Release" <<EOF
Archive: $SUITE
Origin: $ORIGIN
Label: $LABEL
Component: $COMPONENT
Architecture: $arch
EOF
done

apt-ftparchive \
  -o APT::FTPArchive::Release::Origin="$ORIGIN" \
  -o APT::FTPArchive::Release::Label="$LABEL" \
  -o APT::FTPArchive::Release::Suite="$SUITE" \
  -o APT::FTPArchive::Release::Codename="$CODENAME" \
  -o APT::FTPArchive::Release::Components="$COMPONENT" \
  -o APT::FTPArchive::Release::Architectures="$archs" \
  -o APT::FTPArchive::Release::Description="Official APT repository of bash-guard" \
  -o APT::FTPArchive::Release::MD5=false \
  -o APT::FTPArchive::Release::SHA1=false \
  -o APT::FTPArchive::Release::SHA256=true \
  -o APT::FTPArchive::Release::SHA512=true \
  release "dists/$SUITE" > "dists/$SUITE/Release.tmp"
mv "dists/$SUITE/Release.tmp" "dists/$SUITE/Release"

if [[ -n $KEYS ]]; then
  signers=()
  for k in ${KEYS//,/ }; do signers+=(--local-user "$k"); done
  gpg --batch --yes --digest-algo SHA512 "${signers[@]}" -abs -o "dists/$SUITE/Release.gpg" "dists/$SUITE/Release"
  gpg --batch --yes --digest-algo SHA512 "${signers[@]}" --clearsign -o "dists/$SUITE/InRelease" "dists/$SUITE/Release"
  # shellcheck disable=SC2086
  gpg --batch --yes --export ${KEYS//,/ } > "$NAME-archive-keyring.gpg"
  # shellcheck disable=SC2086
  gpg --batch --yes --armor --export ${KEYS//,/ } > "$NAME-archive-keyring.asc"
  gpg --batch --verify "dists/$SUITE/InRelease" 2>/dev/null \
    || { echo "ERROR: the generated InRelease signature does not verify" >&2; exit 1; }
  echo "==> signed with: $KEYS"
else
  echo "WARNING: no GPG key given: the repository is NOT signed (clients would need [trusted=yes])." >&2
fi

echo "==> repository ready in $REPO (suite $SUITE, architectures: $archs)"
