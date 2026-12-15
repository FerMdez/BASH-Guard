# bash-guard: load the interactive hook in Bash login shells.
# /etc/profile.d/bash-guard.sh
# (Non-login interactive shells load it through /etc/bash.bashrc.)
if [ -n "${BASH_VERSION:-}" ] && [ -r /usr/share/bash-guard/bash-guard.bash ]; then
  case $- in
    *i*)
      # Installed path; not available when linting the source tree.
      # shellcheck source=/dev/null
      . /usr/share/bash-guard/bash-guard.bash
      ;;
  esac
fi
