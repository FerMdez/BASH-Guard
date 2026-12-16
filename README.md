<div align="center">

<img src="media/logos/Emblema_Bash-Guard.png" alt="bash-guard logo" width="200">

# BASH-Guard

**A safety net for critical commands on Linux servers and NAS.**
Explains, simulates and asks for confirmation *before* a dangerous command runs.

[![Release](https://img.shields.io/github/v/release/FerMdez/BASH-Guard?sort=semver&display_name=tag&logo=github)](https://github.com/FerMdez/BASH-Guard/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/FerMdez/BASH-Guard/ci.yml?branch=master&logo=githubactions&logoColor=white&label=CI)](https://github.com/FerMdez/BASH-Guard/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue?logo=gnu)](LICENSE)
[![APT repository](https://img.shields.io/badge/APT-signed%20repository-A81D33?logo=debian&logoColor=white)](https://fermdez.github.io/BASH-Guard/)
[![Architectures](https://img.shields.io/badge/arch-amd64%20%7C%20arm64-informational?logo=linux&logoColor=white)](#-installation)
[![Rust](https://img.shields.io/badge/rust-%E2%89%A5%201.85-orange?logo=rust)](https://www.rust-lang.org/)
[![Downloads](https://img.shields.io/github/downloads/FerMdez/BASH-Guard/total?logo=github)](https://github.com/FerMdez/BASH-Guard/releases)
[![Last commit](https://img.shields.io/github/last-commit/FerMdez/BASH-Guard/master)](https://github.com/FerMdez/BASH-Guard/commits/master)

[![Website](https://img.shields.io/badge/website-bash--guard.fermdez.net-2ea44f?logo=googlechrome&logoColor=white)](https://bash-guard.fermdez.net/)
[![Documentation](https://img.shields.io/badge/docs-wiki-8A2BE2?logo=gitbook&logoColor=white)](https://github.com/FerMdez/BASH-Guard/wiki)
[![Sponsor](https://img.shields.io/badge/sponsor-%E2%9D%A4-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/FerMdez)
[![GitHub Sponsors](https://img.shields.io/github/sponsors/FerMdez?logo=githubsponsors&label=sponsors&color=ea4aaa)](https://github.com/sponsors/FerMdez)

🌐 **[bash-guard.fermdez.net](https://bash-guard.fermdez.net/)** · 📚 **[Documentation](https://github.com/FerMdez/BASH-Guard/wiki)** · 💖 **[Sponsor](https://github.com/sponsors/FerMdez)**

**English** · [Español](README.es.md)

</div>

---

**BASH-Guard** intercepts critical commands typed in an interactive Bash session (`rm`, firewall and
network changes, package removals, service stops, disk formatting, reboots, edits of critical
configuration…). **After you press ENTER and before anything runs**, it shows:

- ⚠️ **what the command will do**, in plain language;
- ◉ **a simulation** of the consequences (files and sizes that would disappear, packages APT would
  remove, services that depend on the one you stop, whether your SSH session could be cut…);
- 🚦 the **risk level** (low → critical), warnings and tips;
- ❓ a **confirmation** prompt that defaults to **No**, plus, for deletions, a third option:
  **move to the recycle bin** (purged automatically after 30 days, configurable).

```text
admin@nas01 $ rm -r project notes.txt
╭─ ◆ bash-guard ─────────────────────────────────────────── ■■■■□ HIGH RISK
│
│
│  ▲ WHAT THIS COMMAND WILL DO
│      ➜ Permanently delete 2 items
│      • rm removes files immediately. It does NOT use a recycle bin…
│
│  ◉ SIMULATION — what would happen
│      • project/ — directory · modified 4 s ago · owner admin
│         └ 1,204 files · 87 folders · 2.3 GiB
│         └ "project" and all of its content will become inaccessible
│      • notes.txt — file · 9 B · 1 line · modified 4 s ago · owner admin
│
├──────────────────────────────────────────────────────────────────────────
│  ℹ CHOOSE AN OPTION
│      [y] Yes — run the command exactly as typed
│      [N] No — cancel it completely; nothing is executed (default, ENTER)
│      [t] Trash — MOVE the items to the bash-guard recycle bin instead…
╰─▶ Continue? [y/N/t]:
```

## ✨ Features

| | |
|---|---|
| 🧠 **Understands the command** | 15 analyzers (delete, firewall, network, packages, services, power, disks, permissions, users, processes, overwrite, config files, cron, containers, kernel) decide whether *that exact invocation* is critical: `systemctl status` never asks, `systemctl stop ssh` does. |
| 🔬 **Real, read-only simulations** | `apt-get -s`, `find` without `-delete`, `sed` previews, directory scans, mount points, dependent systemd units, SSH lock-out detection… Nothing destructive is ever executed to simulate. |
| ♻️ **Recycle bin** | Per-user private bin, restore by number/name/path, automatic purge (systemd timer or cron). |
| 🔐 **Works with `sudo`** | Asks **before** `sudo` prompts for the password. |
| 🛟 **Fails safe** | No terminal → cancelled. Broken configuration → defaults. Analyzer error → generic warning, never "run without asking". |
| ⚙️ **One configuration file** | `/etc/bash-guard/config.toml`, validated, comment-preserving edits from the CLI. Custom rules. |
| 🌍 **English & Spanish** | Detected from the system locale. |
| 📜 **Audit trail** | Every decision in syslog: `journalctl -t bash-guard`. |
| 🚀 **Zero overhead** | Unguarded commands never start bash-guard. Scripts, cron and automation are not affected. |

## 📦 Installation

Requirements: **Debian 12+** or **Ubuntu 24.04+** (and derivatives: Raspberry Pi OS, Proxmox VE,
OpenMediaVault, TrueNAS SCALE…), architecture **amd64** or **arm64**, Bash ≥ 4.4.

### From the signed APT repository (recommended)

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/bash-guard-archive-keyring.gpg > /dev/null
sudo tee /etc/apt/sources.list.d/bash-guard.sources > /dev/null <<'EOF'
Types: deb
URIs: https://fermdez.github.io/BASH-Guard
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/bash-guard-archive-keyring.gpg
EOF
sudo apt update && sudo apt install bash-guard
```

Updates then arrive with `sudo apt upgrade`. Verify the key fingerprint and other options in the
**[installation guide](https://github.com/FerMdez/BASH-Guard/wiki/Installation)**.

### From a release `.deb`

Download it from the **[latest release](https://github.com/FerMdez/BASH-Guard/releases/latest)**
(each release ships a signed `SHA256SUMS`) and run:

```bash
sudo apt install ./bash-guard_*_$(dpkg --print-architecture).deb
```

Then open a **new terminal** and run `bash-guard status`.

## ⚡ Quick reference

| Command | What it does |
|---|---|
| `bash-guard --help` | Help (also `-h`, `help`, `help trash`, `help config`, `help rules`) |
| `bash-guard status` | Protection state, configuration, trash, cleanup job |
| `bash-guard explain "rm -rf /var/www"` | Show the warning **without** running anything |
| `bash-guard trash list` / `restore 1` | Recycle bin |
| `sudo bash-guard config set trash.retention_days 15` | Change a setting |
| `sudo bash-guard rules add packages composer` | Guard another command |
| `sudo bash-guard lang es` | Switch to Spanish |
| `command rm file` | Run the real command once, bypassing bash-guard |

Master configuration: **`/etc/bash-guard/config.toml`** · Audit log: **`journalctl -t bash-guard`**

## 📚 Documentation

The full documentation lives in the **[project wiki](https://github.com/FerMdez/BASH-Guard/wiki)**
(also browsable in the [`wiki/`](wiki/Home.md) folder), in **English** and **Spanish**:

| Users & administrators | Developers & maintainers | Help |
|---|---|---|
| [Installation](https://github.com/FerMdez/BASH-Guard/wiki/Installation) | [Architecture](https://github.com/FerMdez/BASH-Guard/wiki/Architecture) | [FAQ & troubleshooting](https://github.com/FerMdez/BASH-Guard/wiki/FAQ) |
| [Usage](https://github.com/FerMdez/BASH-Guard/wiki/Usage) | [Building from source](https://github.com/FerMdez/BASH-Guard/wiki/Building) | [Security & limitations](https://github.com/FerMdez/BASH-Guard/wiki/Security) |
| [Recycle bin](https://github.com/FerMdez/BASH-Guard/wiki/Recycle-Bin) | [Debian packaging](https://github.com/FerMdez/BASH-Guard/wiki/Packaging) | |
| [Configuration](https://github.com/FerMdez/BASH-Guard/wiki/Configuration) | [Releases & APT repository](https://github.com/FerMdez/BASH-Guard/wiki/Releases) | |
| [Categories & rules](https://github.com/FerMdez/BASH-Guard/wiki/Categories-and-Rules) | [Contributing](https://github.com/FerMdez/BASH-Guard/wiki/Contributing) | |
| [CLI reference](https://github.com/FerMdez/BASH-Guard/wiki/CLI-Reference) · [Language](https://github.com/FerMdez/BASH-Guard/wiki/Language) · [Audit](https://github.com/FerMdez/BASH-Guard/wiki/Audit) | | |

## 🔧 Building from source

```bash
sudo apt install cargo rustc dpkg-dev jq
cargo test
scripts/build-deb.sh                 # host architecture → dist/bash-guard_<version>-1_<arch>.deb
scripts/build-deb.sh --arch arm64    # cross-compile (needs gcc-aarch64-linux-gnu + rust target)
scripts/build-deb.sh --arch all      # amd64 + arm64
```

See **[Building](https://github.com/FerMdez/BASH-Guard/wiki/Building)** and
**[Packaging](https://github.com/FerMdez/BASH-Guard/wiki/Packaging)**.

## 🤝 Contributing

Bug reports, ideas for new analyzers and pull requests are welcome: read the
**[contributing guide](https://github.com/FerMdez/BASH-Guard/wiki/Contributing)** first. Security
issues: please follow the **[security policy](SECURITY.md)**.

## 💖 Support the project

bash-guard is free software, developed and maintained in my spare time. If it saved you from a bad
day, please consider **[becoming a sponsor](https://github.com/sponsors/FerMdez)** — it directly
funds new analyzers, testing on more hardware and long-term maintenance. ⭐ Starring the repository
also helps a lot!

## 📄 License

Copyright © 2026 [Fernando Méndez Torrubiano](https://fermdez.net/).
Released under the **GNU General Public License v3.0** (GPL-3.0-only) — see [LICENSE](LICENSE).
Changes are listed in the [CHANGELOG](CHANGELOG.md).
