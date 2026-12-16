<p align="center">
  <img src="https://raw.githubusercontent.com/FerMdez/BASH-Guard/master/media/logos/Emblema_Bash-Guard.png" alt="bash-guard logo" width="140">
</p>

# BASH-Guard — Wiki

> 🌐 **Language:** English · [Español](ES-Home.md)

🌐 [Official website](https://bash-guard.fermdez.net/) · 📦 [Source code](https://github.com/FerMdez/BASH-Guard) ·
⬇️ [Releases](https://github.com/FerMdez/BASH-Guard/releases) · 💖 [Sponsor](https://github.com/sponsors/FerMdez)

**BASH-Guard** is a safety net for production servers, NAS and any Linux machine (Debian / Ubuntu)
where a command typed by mistake can have serious consequences.

When you type a **critical command** in Bash (`rm`, firewall or network changes, removing packages,
stopping services, formatting disks, rebooting, editing critical configuration…) and press
**ENTER**, the command **does not run yet**. bash-guard first shows a card with:

| Section | Content |
|---|---|
| ▲ **What it will do** | A clear explanation of the action and of the options used (`-r`, `-f`, `--purge`…) |
| ◉ **Simulation** | What would *really* happen: files and sizes that disappear, packages APT would remove, services depending on the one you stop, whether your SSH session may be cut… |
| ✖ **Warnings** | Protected paths, essential packages, mount points, vital processes… |
| ✦ **Tips** | Safer alternatives (`netplan try`, `visudo`, `--dry-run`…) |
| ❓ **Confirmation** | `y/N` (default **No**) and, for deletions, **`t` = Trash** |

```text
admin@nas01 $ rm file.txt
╭─ ◆ bash-guard ─────────────────────────────────────────── ■■■□□ MEDIUM RISK
│
│
│  ▲ WHAT THIS COMMAND WILL DO
│      ➜ Permanently delete "file.txt"
│      • rm removes files immediately. It does NOT use a recycle bin…
│
│  ◉ SIMULATION — what would happen
│      • file.txt — file · 11 B · 1 line · modified 2 min ago · owner admin
│         └ "file.txt" and its content will become inaccessible
│
├──────────────────────────────────────────────────────────────────────────
│  ℹ CHOOSE AN OPTION
│      [y] Yes — run the command exactly as typed
│      [N] No — cancel it completely; nothing is executed (default, press ENTER)
│      [t] Trash — instead of deleting, MOVE the items to the bash-guard recycle bin…
╰─▶ Continue? [y/N/t]:
```

## 📚 Contents

### For users and administrators
1. [Installation](Installation.md) — `apt install`, `.deb`, requirements, verification, removal
2. [Usage](Usage.md) — the confirmation flow, `explain`, how to bypass the check, `sudo`
3. [Recycle bin](Recycle-Bin.md) — move, list, restore, automatic purge
4. [Configuration](Configuration.md) — the master file `/etc/bash-guard/config.toml`, key by key
5. [Categories & rules](Categories-and-Rules.md) — which commands are guarded and how they are analysed
6. [CLI reference](CLI-Reference.md) — every `bash-guard` subcommand
7. [Language](Language.md) — English / Spanish
8. [Audit](Audit.md) — decision log in syslog / journald

### For developers and maintainers
9. [Architecture](Architecture.md) — how it works inside
10. [Building step by step](Building.md) — from zero to a binary and green tests
11. [Debian packaging](Packaging.md) — `scripts/build-deb.sh`, maintainer scripts, licences
12. [Releases & APT repository](Releases.md) — versioning policy, signatures, key rotation
13. [Contributing](Contributing.md) — adding an analyzer, translations, tests

### Help
14. [FAQ & troubleshooting](FAQ.md)
15. [Security & limitations](Security.md)

## ⚡ In 30 seconds

```bash
sudo apt install bash-guard          # see "Installation" to add the repository
# open a NEW terminal
bash-guard status                    # is this shell protected?
bash-guard explain "rm -rf /var/www" # try it without running anything
bash-guard --help                    # full help
```

> **Philosophy:** bash-guard protects against **human mistakes** in interactive shells. It does not
> interfere with scripts, cron or automation, and it is not a security barrier against malicious
> users (see [Security & limitations](Security.md)).
