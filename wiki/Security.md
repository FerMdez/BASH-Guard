# Security & limitations

> 🌐 **Language:** English · [Español](ES-Seguridad.md)

## What bash-guard IS

A **safety net against human mistakes** in interactive sessions: the `rm -rf` in the wrong
directory, the `iptables -F` over SSH, the `apt autoremove` that takes half the system with it, the
`crontab -r` instead of `-e`, the `mkfs` on `/dev/sdb` instead of `/dev/sdc`…

## What it is NOT

**It is not a security barrier** against malicious users or programs:

- Anyone can use `command rm`, `/usr/bin/rm`, another shell (`sh`, `zsh`), a script, Python…
- It only intercepts what is typed in **interactive Bash**.
- `xargs rm`, `find -exec rm` inside other programs, `make`, etc. call the binaries directly.

For real access control use permissions, restrictive `sudoers`, AppArmor/SELinux, backups and
snapshots (ZFS/Btrfs/LVM).

## Safe design decisions

| Situation | Behaviour |
|---|---|
| No terminal to ask | **Cancels** (exit 1) |
| Empty answer, EOF, Ctrl+C/D, timeout | **Cancels** |
| Internal analyzer error | Shows a **generic warning** and asks anyway |
| Configuration with errors | Uses the **default values** (it is not disabled) |
| Missing binary (half-done removal) | Warns and runs the command (so as not to break the shell) |
| Simulations | Only read-only or *dry-run* operations, with timeout |
| `BASH_GUARD=off` | Only if `allow_bypass = true`, and it is logged |

## Recycle bin

- Private `0700` folder per user inside a `1777` base with the *sticky bit*.
- Folders that are symbolic links or belong to another owner are rejected.
- IDs are strictly validated; root's purge never follows paths written by users.
- **Data in the recycle bin still exists**: if you delete sensitive information so that it stops
  existing, use `y` (delete) or `shred`, not the recycle bin. Also take into account the GDPR and
  your retention policies.

## Privacy

Only decisions about **critical** commands are logged to syslog (not everything you type). It can be
disabled with `audit.syslog = false`.

## Integrity of what you install

- Release commits and tags are signed (*Verified* on GitHub).
- The APT repository (`Release`/`InRelease`) and every release's `SHA256SUMS` are signed with the
  archive key; see [Installation](Installation.md) for verification and
  [Releases & APT repository](Releases.md#signing-keys-and-their-rotation) for the key policy.

## Reporting vulnerabilities

Open a private *Security Advisory* on GitHub (*Security* tab) instead of a public issue. See the
[security policy](https://github.com/FerMdez/BASH-Guard/blob/master/SECURITY.md).
