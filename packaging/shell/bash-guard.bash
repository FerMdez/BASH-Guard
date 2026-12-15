# shellcheck shell=bash
# =============================================================================
#  bash-guard - interactive shell hook
#  /usr/share/bash-guard/bash-guard.bash
#
#  Loaded by /etc/bash.bashrc (and /etc/profile.d/bash-guard.sh) for every
#  INTERACTIVE Bash session. It defines small wrapper functions for the
#  guarded commands (see `bash-guard rules`), so that after pressing ENTER
#  bash-guard can explain, simulate and ask for confirmation.
#
#  Scripts, cron jobs and non-interactive shells are never affected.
#  Per-user opt-out (not recommended on production): add to ~/.bashrc
#      export BASH_GUARD_NO_HOOK=1
#  (it must be set before /etc/bash.bashrc runs, e.g. in ~/.bash_profile)
# =============================================================================

# Only interactive Bash.
[ -n "${BASH_VERSION:-}" ] || return 0 2>/dev/null || exit 0
case $- in
  *i*) ;;
  *) return 0 ;;
esac

# Loaded once per shell (both bash.bashrc and profile.d may source us).
[[ -n ${__BASH_GUARD_LOADED:-} ]] && return 0
[[ -n ${BASH_GUARD_NO_HOOK:-} ]] && return 0

__bash_guard_bin=/usr/bin/bash-guard
[[ -x $__bash_guard_bin ]] || { unset __bash_guard_bin; return 0; }

__bash_guard_code=$("$__bash_guard_bin" init bash 2>/dev/null) || __bash_guard_code=
if [[ -n $__bash_guard_code ]]; then
  eval "$__bash_guard_code"
  __BASH_GUARD_LOADED=1
fi
unset __bash_guard_code __bash_guard_bin
