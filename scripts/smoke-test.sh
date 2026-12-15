#!/usr/bin/env bash
# =============================================================================
#  Smoke test of a bash-guard binary WITHOUT installing it.
#
#  Usage:  scripts/smoke-test.sh [path/to/bash-guard]
#          (default: target/release/bash-guard)
#
#  Uses a temporary configuration and trash directory, so it never touches
#  /etc/bash-guard or /var/lib/bash-guard and can run as an unprivileged user.
# =============================================================================
# The checks below are run by "bash -c '...'": the variables must expand in
# the child shell, so single quotes are intentional.
# shellcheck disable=SC2016
set -euo pipefail

cd "$(dirname "$0")/.."
BIN=$(readlink -f "${1:-target/release/bash-guard}")
[[ -x $BIN ]] || { echo "binary not found: $BIN (run: cargo build --release)" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/trash"
chmod 1777 "$TMP/trash"
sed "s#/var/lib/bash-guard/trash#$TMP/trash#" packaging/config/config.toml > "$TMP/config.toml"
export BASH_GUARD_CONFIG=$TMP/config.toml BIN TMP

check() {
  local msg=$1; shift
  if "$@"; then
    printf '  \033[32m✔\033[0m %s\n' "$msg"
  else
    printf '  \033[31m✖ %s\033[0m\n' "$msg" >&2
    exit 1
  fi
}

# Runs "bash-guard check" WITHOUT a controlling terminal (setsid: new session,
# so /dev/tty cannot be opened even when the test is started from a terminal)
# and compares the exit status.
check_rc() {
  local want=$1 rc=0; shift
  setsid -w "$BIN" check -- "$@" </dev/null >/dev/null 2>&1 || rc=$?
  [[ $rc == "$want" ]]
}

check "--version"                         bash -c '"$BIN" --version >/dev/null'
check "--help"                            bash -c '"$BIN" --help >/dev/null'
check "default configuration is valid"    bash -c '"$BIN" config validate >/dev/null'
check "generated hook is valid Bash"      bash -c '"$BIN" init bash > "$TMP/hook.bash" && bash -n "$TMP/hook.bash"'

touch "$TMP/keep.txt"
check "explain never executes anything"   bash -c '"$BIN" explain "rm -rf $TMP/keep.txt" >/dev/null && test -e "$TMP/keep.txt"'
check "fail-safe: critical command cancelled without a TTY (exit 1)" check_rc 1 rm "$TMP/keep.txt"
check "the file was NOT deleted"          test -e "$TMP/keep.txt"
check "non-critical invocation allowed (exit 0)" check_rc 0 rm "$TMP/does-not-exist"

echo "==> smoke test passed: $("$BIN" --version | head -1)"
