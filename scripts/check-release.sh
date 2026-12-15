#!/usr/bin/env bash
# =============================================================================
#  Pre-release consistency checks for bash-guard.
#
#  Usage:  scripts/check-release.sh [--allow-unreleased]
#
#  Verifies that everything that carries the version number agrees with
#  Cargo.toml, so a release can never be published half-updated:
#     - Cargo.toml   package.version is valid SemVer
#     - Cargo.lock   contains the same version for bash-guard
#     - CHANGELOG.md has a dated "## [X.Y.Z] - YYYY-MM-DD" section
#                    (unless --allow-unreleased)
#     - man page     .TH header and VERSION section mention X.Y.Z
#     - LICENSE      is the GPL-3.0 text and matches the Cargo.toml licence
#     - packaging    maintainer scripts are POSIX sh with "set -e"
# =============================================================================
set -euo pipefail

cd "$(dirname "$0")/.."

ALLOW_UNRELEASED=0
[[ ${1:-} == --allow-unreleased ]] && ALLOW_UNRELEASED=1

errors=0
ok()  { printf '  \033[32m✔\033[0m %s\n' "$*"; }
bad() { printf '  \033[31m✖\033[0m %s\n' "$*" >&2; errors=$((errors + 1)); }

field() { tr -d '\r' < Cargo.toml | sed -n "/^\[package\]/,/^\[/s/^$1 *= *\"\(.*\)\"/\1/p" | head -1; }

VERSION=$(field version)
echo "==> bash-guard $VERSION"

if [[ $VERSION =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$ ]]; then
  ok "Cargo.toml version is valid SemVer ($VERSION)"
else
  bad "Cargo.toml version '$VERSION' is not valid SemVer (X.Y.Z or X.Y.Z-pre)"
fi

if tr -d '\r' < Cargo.lock | awk -v v="$VERSION" '
     /^name = "bash-guard"$/ { found = 1; next }
     found && /^version = / { exit !($3 == "\"" v "\"") }
   '; then
  ok "Cargo.lock is in sync"
else
  bad "Cargo.lock does not contain bash-guard $VERSION (run: cargo update -p bash-guard --offline)"
fi

if grep -qE "^## \[$(printf '%s' "$VERSION" | sed 's/\./\\./g')\] - [0-9]{4}-[0-9]{2}-[0-9]{2}" CHANGELOG.md; then
  ok "CHANGELOG.md has a dated section for $VERSION"
elif (( ALLOW_UNRELEASED )); then
  ok "CHANGELOG.md has no section for $VERSION yet (allowed in development)"
else
  bad "CHANGELOG.md has no '## [$VERSION] - YYYY-MM-DD' section"
fi

if grep -q "^\.TH .*\"bash-guard $VERSION\"" packaging/man/bash-guard.1 \
   && grep -A1 '^\.SH VERSION' packaging/man/bash-guard.1 | grep -q "bash-guard $VERSION"; then
  ok "man page mentions $VERSION"
else
  bad "packaging/man/bash-guard.1 does not mention bash-guard $VERSION (.TH header and VERSION section)"
fi

if [[ $(field license) == GPL-3.0-only ]] && grep -q 'GNU GENERAL PUBLIC LICENSE' LICENSE \
   && grep -q 'Version 3, 29 June 2007' LICENSE; then
  ok "LICENSE is GPL-3.0 and matches Cargo.toml"
else
  bad "LICENSE / Cargo.toml licence mismatch (expected GPL-3.0-only)"
fi

for s in packaging/debian/postinst packaging/debian/prerm packaging/debian/postrm; do
  if head -1 "$s" | grep -qx '#!/bin/sh' && grep -qx 'set -e' "$s"; then
    ok "$s: #!/bin/sh + set -e"
  else
    bad "$s must start with #!/bin/sh and use 'set -e' (Debian Policy §10.4, §6.1)"
  fi
done

if (( errors )); then
  echo "==> $errors problem(s) found: fix them before releasing." >&2
  exit 1
fi
echo "==> release metadata is consistent."
