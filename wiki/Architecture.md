# Architecture

> 🌐 **Language:** English · [Español](ES-Arquitectura.md)

## Overview

```text
 The user types:  rm -r project  ⏎
        │
        ▼
 ┌──────────────────────────── interactive Bash ───────────────────────────┐
 │  /etc/bash.bashrc ──► /usr/share/bash-guard/bash-guard.bash             │
 │        eval "$(bash-guard init bash)"   (once per shell)                │
 │                                                                         │
 │  rm() { __bash_guard_exec 'rm' "$@"; }      ← wrapper function          │
 │  sudo() { …check --sudo… ; command sudo "$@"; }                         │
 │                                                                         │
 │  __bash_guard_exec rm -r project                                        │
 │     ├─► bash-guard check -- rm -r project   (arguments ALREADY expanded)│
 │     │        exit 0 → command rm -r project                             │
 │     │        exit 1 → cancelled (return 1)                              │
 │     │        exit 2 → moved to the recycle bin (return 0)               │
 └─────┴───────────────────────────────────────────────────────────────────┘
                    │
                    ▼
 ┌──────────────────────── bash-guard check (Rust) ────────────────────────┐
 │ config::load()  →  /etc/bash-guard/config.toml (+ defaults)             │
 │ i18n::set_lang  →  en / es                                              │
 │ analysis::analyze(ctx)                                                  │
 │    ├─ category_of("rm") = "delete"  → delete::analyze                   │
 │    ├─ Verdict::Safe   → exit 0 (no question)                            │
 │    └─ Verdict::Risky(Analysis{risk, action, effects, warnings, trash})  │
 │ + [[custom]] rules  + min_risk filter                                   │
 │ render::card()  → /dev/tty (colours, Unicode, terminal width)           │
 │ read the answer from /dev/tty  (default: No)                            │
 │ audit::log()    → syslog                                                │
 │ trash::put()    → /var/lib/bash-guard/trash/<uid>/                      │
 └─────────────────────────────────────────────────────────────────────────┘
```

### Why wrapper functions and not `trap DEBUG`?

Three approaches were evaluated:

| Approach | Problems |
|---|---|
| `bind -x` on ENTER (intercept the line) | Bash must be *parsed* (quotes, `$()`, `&&`, heredocs, wildcards…); fragile |
| `trap … DEBUG` + `extdebug` | Fires for **everything** (prompt, other people's functions, completion), complicates `$?`, interferes with other tools (`bash-preexec`, starship…) and cannot cancel properly in subshells/pipes |
| **Functions named after the command** ✅ | Bash has already resolved quotes, variables, wildcards and redirections: we receive **exactly** the arguments the program would receive. Works in `&&`, `;`, loops, subshells and pipes. If cancelled, the function returns `1` |

The functions are only defined in **interactive shells**, so scripts and cron do not change.
`command <cmd>` (builtin) skips functions, which provides a standard way out.

The binary is invoked with `</dev/null` and reads/writes directly on **`/dev/tty`**, so it works even
when the command is part of a pipe (`cat x | rm …`) and does not consume the command's input.

## Modules (Rust)

```text
src/
├── main.rs            start-up (default SIGPIPE) → cli::run
├── cli.rs             subcommands: help, status, explain, rules, trash, config, lang, enable…
├── guard.rs           `check`: interception flow, sudo parsing, answer, recycle bin through sudo
├── shell.rs           `init bash`: generates the functions; hook status
├── config.rs          serde model, validation, embedded template, editing with toml_edit
├── i18n.rs            active language, locale detection, tr!/trf! macros
├── ui.rs              ANSI colours, Unicode/ASCII symbols, widths, line wrapping, cards, tables
├── render.rs          warning card, options, answer parsing
├── trash.rs           put / list / find / restore / delete / purge, cross-filesystem copy
├── audit.rs           syslog(3)
├── args.rs            GNU-style option parser and `shell_split` (for `explain`)
├── util.rs            sizes, dates, paths, users, mounts, processes, SSH, probes with timeout
└── analysis/
    ├── mod.rs         Risk, Analysis, Verdict, Ctx, dispatch by category, custom rules
    ├── delete.rs      rm, rmdir, unlink, shred, wipe, find -delete
    ├── firewall.rs    iptables*, nft, ufw, firewall-cmd
    ├── network.rs     ip, ifconfig, ifup/down, nmcli, netplan, route, hostname…
    ├── packages.rs    apt (apt-get -s simulation), dpkg, snap, flatpak, pip…
    ├── services.rs    systemctl, service, update-rc.d, journalctl
    ├── disk.rs        mkfs, partitions, dd, mount/umount, LVM, mdadm, ZFS, LUKS…
    ├── files.rs       chmod (mode computation), chown, mv/cp/ln/rsync/truncate, editors, sed -i, tee
    └── misc.rs        power, users, processes, cron, containers, sysctl/kernel, generic
```

### Analysis model

```rust
pub enum Verdict { Safe, Risky(Analysis), Unknown }

pub struct Analysis {
    pub category: String,
    pub risk: Risk,                 // Low | Medium | High | Critical
    pub action: String,             // «Permanently delete "x"»
    pub summary: Vec<String>,       // explanation of the options
    pub effects: Vec<Effect>,       // simulation (indent + tone: Bad/Warn/Good/Muted)
    pub warnings: Vec<String>,
    pub tips: Vec<String>,
    pub trash: Option<TrashPlan>,   // whether the recycle bin is offered
}
```

Each analyzer receives a `Ctx` (configuration, name, arguments, whether it runs through `sudo`,
whether it runs as root, lazy SSH information) and returns a `Verdict`. `Unknown` produces the generic
warning.

### Design principles

- **Never run anything destructive to simulate.** Probes are read-only (`apt-get -s`,
  `find … -print`, `sed` without `-i`, `systemctl show`, `blkid`, `ip route get`), with a **timeout**
  and in their own process group (killed if they take too long).
- **Fail safe.** No terminal → cancel. Error in an analyzer (`panic`) → generic warning, never "run
  without asking". Broken configuration → defaults + warning.
- **Fast.** Unguarded commands do not start any process. Directory walks are bounded (number of
  entries and milliseconds) and do not cross into other filesystems.
- **No runtime dependencies** besides libc. Minimal build dependencies: `libc`, `serde`,
  `serde_json`, `toml`, `toml_edit`.

## Recycle bin: security

- Base `1777` (sticky) and per-UID folder `0700` created by the user themselves; rejected if it is a
  symbolic link or belongs to another user.
- IDs (`YYYYMMDD-HHMMSS-xxxx`) are validated (`[A-Za-z0-9-]`) and must match the name of the `info`
  file: a user cannot make root's purge delete arbitrary paths.
- Three-step write: temporary metadata → move data → publish metadata.

## Generated Bash hook (excerpt)

```bash
__BASH_GUARD_BIN='/usr/bin/bash-guard'
__bash_guard_exec() {
  local __bg_name=$1 __bg_rc; shift
  "$__BASH_GUARD_BIN" check -- "$__bg_name" "$@" </dev/null
  __bash_guard_after $? "$__bg_name"; __bg_rc=$?
  case $__bg_rc in
    0) command "$__bg_name" "$@" ;;
    2) return 0 ;;
    *) return $__bg_rc ;;
  esac
}
rm() { __bash_guard_exec 'rm' "$@"; }
mkfs.ext4() { __bash_guard_exec 'mkfs.ext4' "$@"; }
…
```

Configuration wildcards (`mkfs.*`) are expanded against the executables in `PATH` when the hook is
generated.

## Manual integration (portable `.tar.gz`)

On systems without the Debian package:

```bash
sudo install -m 0755 bash-guard /usr/local/bin/bash-guard
sudo bash-guard __install                      # configuration + recycle bin
echo 'eval "$(bash-guard init bash)"' >> ~/.bashrc
# daily purge (cron):
echo '17 3 * * * root /usr/local/bin/bash-guard trash purge --quiet' | sudo tee /etc/cron.d/bash-guard
```
