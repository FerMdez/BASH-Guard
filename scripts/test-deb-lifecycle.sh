#!/usr/bin/env bash
# =============================================================================
#  Full life-cycle test of the bash-guard Debian package.
#
#  Run it as root inside a CLEAN, disposable Debian/Ubuntu system (container or
#  VM). It never touches anything that the package itself does not manage, but
#  it does install, upgrade, remove and purge packages.
#
#  Usage:
#     scripts/test-deb-lifecycle.sh <package.deb> [--previous <old.deb>]
#                                   [--from-repo <apt-repo-url> <keyring.gpg|.asc>]
#
#  Stages:
#     1. fresh install            (apt resolves the declared dependencies)
#     2. functional smoke test    (status, explain, hook, fail-safe without TTY)
#     3. dpkg integrity           (dpkg --verify / md5sums, file ownership)
#     4. upgrade                  (from --previous or from the published repo,
#                                  keeping the administrator's configuration)
#     5. remove                   (hook removed, configuration kept)
#     6. reinstall over the kept configuration
#     7. purge                    (no leftovers on the filesystem)
#
#  Example in a throw-away container:
#     docker run --rm -v "$PWD":/src -w /src debian:12 \
#        scripts/test-deb-lifecycle.sh dist/bash-guard_1.0.0-1_amd64.deb
# =============================================================================
# bash -c '...' checks expand their variables in the child shell on purpose.
# shellcheck disable=SC2016,SC1091
set -euo pipefail

DEB=""
PREVIOUS=""
REPO_URL=""
REPO_KEYRING=""
while [[ $# -gt 0 ]]; do
  case $1 in
    --previous) PREVIOUS=${2:?}; shift ;;
    --from-repo) REPO_URL=${2:?}; REPO_KEYRING=${3:?}; shift 2 ;;
    -h|--help) sed -n '2,26p' "$0"; exit 0 ;;
    *) DEB=$1 ;;
  esac
  shift
done
[[ -n $DEB && -f $DEB ]] || { echo "usage: $0 <package.deb> [--previous <old.deb>] [--from-repo <url> <keyring>]" >&2; exit 2; }
[[ $(id -u) == 0 ]] || { echo "must run as root (inside a disposable container/VM)" >&2; exit 2; }

DEB=$(readlink -f "$DEB")
[[ -z $PREVIOUS ]] || PREVIOUS=$(readlink -f "$PREVIOUS")
[[ -z $REPO_KEYRING ]] || REPO_KEYRING=$(readlink -f "$REPO_KEYRING")
export DEBIAN_FRONTEND=noninteractive
APT=(apt-get -y -q -o Dpkg::Use-Pty=0 -o APT::Install-Recommends=false)

PASS=0
step() { printf '\n\033[1;36m==> %s\033[0m\n' "$*"; }
ok()   { PASS=$((PASS + 1)); printf '  \033[32m✔\033[0m %s\n' "$*"; }
fail() { printf '  \033[31m✖ %s\033[0m\n' "$*" >&2; exit 1; }
check() { local msg=$1; shift; if "$@"; then ok "$msg"; else fail "$msg"; fi; }

pkg_version() { dpkg-deb -f "$1" Version; }
installed_version() { dpkg-query -W -f='${Version}' bash-guard 2>/dev/null || true; }
pkg_state() { dpkg-query -W -f='${db:Status-Abbrev}' bash-guard 2>/dev/null | tr -d ' ' || true; }
hook_present() { grep -qF '# >>> bash-guard >>>' /etc/bash.bashrc; }

# Snapshot of the filesystem areas the package may touch (leftover detection).
snapshot() {
  find /etc /usr /var/lib -xdev \( -path /var/lib/apt -o -path /var/lib/dpkg -o -path /var/cache \
       -o -path /var/lib/systemd/deb-systemd-helper-enabled -o -path /var/lib/systemd/deb-systemd-helper-masked \
       -o -path /var/lib/systemd/timers \
       -o -path /var/lib/ucf -o -path /etc/ld.so.cache \) -prune -o -print 2>/dev/null | LC_ALL=C sort
}

smoke_test() {
  check "binary runs (--version)"               bash-guard --version
  check "help is shown"                          bash -c 'bash-guard --help >/dev/null'
  check "status works"                           bash -c 'bash-guard status >/dev/null'
  check "configuration is valid"                 bash-guard config validate
  check "explain does not execute anything"      bash -c 'touch /tmp/bg-lifecycle && bash-guard explain "rm -f /tmp/bg-lifecycle" >/dev/null && test -e /tmp/bg-lifecycle'
  check "hook code is valid Bash"                bash -c 'bash-guard init bash > /tmp/bg-hook.bash && bash -n /tmp/bg-hook.bash'
  check "interactive shells load the hook"       bash -c "bash -ic 'type -t rm' </dev/null 2>/dev/null | grep -qx function"
  check "login shells load the hook"             bash -c "bash -lic 'type -t rm' </dev/null 2>/dev/null | grep -qx function"
  # Without a terminal a critical command must be cancelled (fail-safe).
  # setsid: no controlling terminal, even if the test runs in an interactive
  # "docker run -it".
  local rc=0
  setsid -w bash-guard check -- rm /tmp/bg-lifecycle </dev/null >/dev/null 2>&1 || rc=$?
  check "critical command without a TTY is cancelled (exit 1)" test "$rc" = 1
  check "the file was NOT deleted"               test -e /tmp/bg-lifecycle
  rm -f /tmp/bg-lifecycle /tmp/bg-hook.bash
}

integrity_test() {
  check "dpkg --verify reports no modified files" bash -c '! dpkg --verify bash-guard | grep -v " c /etc/" | grep -q .'
  check "/usr/bin/bash-guard owned by the package" bash -c 'dpkg -S /usr/bin/bash-guard | grep -q "^bash-guard:"'
  check "/usr/bin/bashguard alias owned by the package" bash -c 'dpkg -S /usr/bin/bashguard | grep -q "^bash-guard:"'
  check "bashguard alias runs bash-guard"        bash -c '[ "$(bashguard --version)" = "$(bash-guard --version)" ]'
  check "bashguard man page alias installed"     test -s /usr/share/man/man1/bashguard.1.gz
  check "man page installed"                     test -s /usr/share/man/man1/bash-guard.1.gz
  check "copyright file installed"               test -s /usr/share/doc/bash-guard/copyright
  check "changelog.Debian installed"             test -s /usr/share/doc/bash-guard/changelog.Debian.gz
  check "bash completion installed"              test -s /usr/share/bash-completion/completions/bash-guard
  check "trash directory has mode 1777"          bash -c '[ "$(stat -c %a /var/lib/bash-guard/trash)" = 1777 ]'
  check "master configuration created"           test -s /etc/bash-guard/config.toml
}

step "System: $(. /etc/os-release && echo "$PRETTY_NAME") · $(dpkg --print-architecture)"
# Minimised container images (Ubuntu) tell dpkg to skip /usr/share/doc and
# /usr/share/man. Real systems install them, so behave like a real system.
rm -f /etc/dpkg/dpkg.cfg.d/excludes
"${APT[@]}" update >/dev/null
"${APT[@]}" install ca-certificates >/dev/null
BEFORE=$(mktemp)
snapshot > "$BEFORE"
check "package architecture matches the system" \
  bash -c "[ \"\$(dpkg-deb -f '$DEB' Architecture)\" = \"\$(dpkg --print-architecture)\" ]"

# --- Stage 1-4: install (or upgrade from an older version) -------------------
if [[ -n $PREVIOUS || -n $REPO_URL ]]; then
  step "Install the PREVIOUS version"
  if [[ -n $PREVIOUS ]]; then
    "${APT[@]}" install "$PREVIOUS" >/dev/null
  else
    # APT accepts binary (.gpg) and ASCII-armoured (.asc) keyrings in
    # signed-by, as long as the file extension matches the format.
    KR=/etc/apt/keyrings/bash-guard-test-keyring.${REPO_KEYRING##*.}
    install -D -m 0644 "$REPO_KEYRING" "$KR"
    printf 'Types: deb\nURIs: %s\nSuites: stable\nComponents: main\nSigned-By: %s\n' "$REPO_URL" "$KR" \
      > /etc/apt/sources.list.d/bash-guard.sources
    if ! "${APT[@]}" update >/dev/null 2>&1; then
      # First release: the repository does not exist yet.
      echo "  (the APT repository is not reachable yet: upgrade test skipped)"
      rm -f /etc/apt/sources.list.d/bash-guard.sources
      "${APT[@]}" update >/dev/null
    fi
    if apt-cache show bash-guard >/dev/null 2>&1; then
      "${APT[@]}" install bash-guard >/dev/null
    else
      echo "  (the repository has no bash-guard package yet: upgrade test skipped)"
    fi
  fi
  OLD=$(installed_version)
  if [[ -n $OLD ]]; then
    ok "previous version installed: $OLD"
    if dpkg --compare-versions "$OLD" ge "$(pkg_version "$DEB")"; then
      echo "  (installed version $OLD >= $(pkg_version "$DEB"): upgrade test not applicable)"
      # The installed package is NOT the one under test (e.g. the same version
      # already published, rebuilt with other timestamps): remove it so the
      # rest of the test runs on $DEB, installed from scratch.
      "${APT[@]}" purge bash-guard >/dev/null
    else
      # Simulate an administrator's change that must survive the upgrade.
      bash-guard config set trash.retention_days 17 >/dev/null
      step "Upgrade $OLD -> $(pkg_version "$DEB")"
      "${APT[@]}" install "$DEB" >/dev/null
      check "new version installed"            test "$(installed_version)" = "$(pkg_version "$DEB")"
      check "administrator's setting preserved" test "$(bash-guard config get trash.retention_days)" = 17
      check "hook block present exactly once"   test "$(grep -cF '# >>> bash-guard >>>' /etc/bash.bashrc)" = 1
    fi
  fi
  # From here on only the package under test may be a candidate: with the
  # repository still configured, a published package with the SAME version but
  # different content (different build timestamps) competes with $DEB and APT
  # treats "install --reinstall $DEB" as a downgrade.
  if [[ -n $REPO_URL ]]; then
    rm -f /etc/apt/sources.list.d/bash-guard.sources /etc/apt/keyrings/bash-guard-test-keyring.*
    "${APT[@]}" update >/dev/null
  fi
fi

if [[ $(installed_version) != "$(pkg_version "$DEB")" ]]; then
  step "Fresh install of $(basename "$DEB")"
  "${APT[@]}" install "$DEB"
fi
check "package state is 'ii'" test "$(pkg_state)" = ii
check "hook added to /etc/bash.bashrc" hook_present

step "Smoke test"
smoke_test
step "Package integrity"
integrity_test

step "Reinstall the same version (idempotent maintainer scripts)"
"${APT[@]}" install --reinstall "$DEB" >/dev/null
check "hook block present exactly once" test "$(grep -cF '# >>> bash-guard >>>' /etc/bash.bashrc)" = 1

# --- Stage 5: remove ---------------------------------------------------------
step "Remove (configuration must be kept)"
bash-guard config set trash.retention_days 21 >/dev/null
"${APT[@]}" remove bash-guard >/dev/null
check "package state is 'rc'"            test "$(pkg_state)" = rc
check "binary removed"                   test ! -e /usr/bin/bash-guard
check "bashguard alias removed"          test ! -L /usr/bin/bashguard
check "hook removed from /etc/bash.bashrc" bash -c '! grep -qF "# >>> bash-guard >>>" /etc/bash.bashrc'
check "configuration kept"               test -s /etc/bash-guard/config.toml
check "interactive shells still work"    bash -c "bash -ic 'true' </dev/null 2>/dev/null"

# --- Stage 6: reinstall over the kept configuration --------------------------
step "Reinstall over the kept configuration"
"${APT[@]}" install "$DEB" >/dev/null
check "configuration reused"             test "$(bash-guard config get trash.retention_days)" = 21
check "hook restored"                    hook_present

# --- Stage 7: purge ----------------------------------------------------------
step "Purge (nothing may be left behind)"
"${APT[@]}" purge bash-guard >/dev/null
rm -f /etc/apt/sources.list.d/bash-guard.sources /etc/apt/keyrings/bash-guard-test-keyring.*
check "package unknown to dpkg"          test -z "$(pkg_state)"
check "hook removed"                     bash -c '! grep -qF "bash-guard" /etc/bash.bashrc'
check "/etc/bash-guard removed"          test ! -e /etc/bash-guard
check "/var/lib/bash-guard removed"      test ! -e /var/lib/bash-guard
AFTER=$(mktemp)
snapshot > "$AFTER"
LEFT=$(comm -13 "$BEFORE" "$AFTER" | grep -i 'bash-guard' || true)
[[ -z $LEFT ]] || printf '    leftover: %s\n' "$LEFT" >&2
check "no leftovers on the filesystem"   test -z "$LEFT"

printf '\n\033[1;32m✔ Life-cycle test passed (%d checks) on %s/%s\033[0m\n' \
  "$PASS" "$(. /etc/os-release && echo "$ID-$VERSION_ID")" "$(dpkg --print-architecture)"
