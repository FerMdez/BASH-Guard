# Installation

> 🌐 **Language:** English · [Español](ES-Instalacion.md)

## Requirements

| Requirement | Details |
|---|---|
| System | **Debian 12+** or **Ubuntu 24.04+** (and derivatives: Raspberry Pi OS, Proxmox VE, OpenMediaVault, TrueNAS SCALE…) |
| Architecture | `amd64` (x86_64) or `arm64` (aarch64: Raspberry Pi 3/4/5 with a 64-bit OS, ARM NAS, AWS Graviton, Ampere…) |
| Shell | Bash ≥ 4.4 |
| Optional | `bash-completion` (recommended), systemd (cron is used otherwise) |

> The packages are built against glibc 2.36 (Debian 12). On older systems, build from source: see
> [Building](Building.md).

## Option A — Signed APT repository (recommended)

You will receive updates with `apt upgrade`.

```bash
# 1. Public key of the repository
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/bash-guard-archive-keyring.gpg > /dev/null

# 2. Add the repository (deb822 format)
sudo tee /etc/apt/sources.list.d/bash-guard.sources > /dev/null <<'EOF'
Types: deb
URIs: https://fermdez.github.io/BASH-Guard
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/bash-guard-archive-keyring.gpg
EOF

# 3. Install
sudo apt update
sudo apt install bash-guard
```

### Check the key

Before step 3 you can check the fingerprint of the downloaded key:

```bash
gpg --show-keys /etc/apt/keyrings/bash-guard-archive-keyring.gpg
```

It must match the fingerprint published on the repository page
(<https://fermdez.github.io/BASH-Guard/>) and in the notes of every release.

### Automatic key rotation (optional, recommended)

```bash
sudo apt install bash-guard-archive-keyring
sudo sed -i 's#/etc/apt/keyrings/bash-guard-archive-keyring.gpg#/usr/share/keyrings/bash-guard-archive-keyring.gpg#' \
  /etc/apt/sources.list.d/bash-guard.sources
sudo rm /etc/apt/keyrings/bash-guard-archive-keyring.gpg
```

From then on, when the repository key is extended or replaced, the new one arrives automatically
with `apt upgrade`.

### Systems using the classic `.list` format

```bash
echo "deb [signed-by=/etc/apt/keyrings/bash-guard-archive-keyring.gpg] https://fermdez.github.io/BASH-Guard stable main" \
  | sudo tee /etc/apt/sources.list.d/bash-guard.list
```

## Option B — `.deb` package from a release

Download the `.deb` for your architecture from the
[releases page](https://github.com/FerMdez/BASH-Guard/releases/latest) and, optionally, verify it:

```bash
curl -fsSLO https://github.com/FerMdez/BASH-Guard/releases/latest/download/SHA256SUMS
curl -fsSLO https://github.com/FerMdez/BASH-Guard/releases/latest/download/SHA256SUMS.asc
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg -o bash-guard-archive-keyring.gpg
gpg --no-default-keyring --keyring ./bash-guard-archive-keyring.gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS

sudo apt install ./bash-guard_*_$(dpkg --print-architecture).deb
```

(`apt install ./file.deb` resolves dependencies; `dpkg -i` also works.)

## Option C — Portable binary (`.tar.gz`)

For non-Debian distributions every release includes `bash-guard-<version>-linux-<arch>.tar.gz` with
the binary, the man page and the completion script. Shell integration and the scheduled purge of
the recycle bin must be set up by hand (see [Architecture](Architecture.md)).

## Option D — Build from source

See [Building step by step](Building.md) and [Packaging](Packaging.md).

## What does the installation do?

The `postinst` script of the package:

1. **Creates the master file** `/etc/bash-guard/config.toml` (if it does not exist).
   - Detects the system language (`LANG`, `LC_ALL`, `LC_MESSAGES`, `/etc/default/locale`): if it is
     **Spanish** (`es_*`), it sets `language = "es"`; otherwise `"en"`.
   - If it already existed (upgrade), it is **left untouched**.
2. **Creates the recycle bin** `/var/lib/bash-guard/trash` with mode `1777` (like `/tmp`); every user
   gets a private `0700` folder inside.
3. **Enables the Bash hook** by adding a delimited block to `/etc/bash.bashrc`:
   ```bash
   # >>> bash-guard >>>
   if [ -r /usr/share/bash-guard/bash-guard.bash ]; then
       . /usr/share/bash-guard/bash-guard.bash
   fi
   # <<< bash-guard <<<
   ```
   and installs `/etc/profile.d/bash-guard.sh` for login shells.
4. **Schedules the daily cleanup** of the recycle bin:
   - with systemd: `bash-guard-purge.timer` (daily, random delay up to 1 h, `Persistent=true`);
   - without systemd: `/etc/cron.daily/bash-guard`.
   - If you disable the timer (`systemctl disable bash-guard-purge.timer`), upgrades respect it.
5. Installs **Bash completion** (`/usr/share/bash-completion/completions/bash-guard`) and the man page
   (`man bash-guard`).
6. Provides the **`bashguard` alias** (`/usr/bin/bashguard` → `bash-guard`), with its own completion
   and man page (`man bashguard`).

### Installed files

| Path | Purpose |
|---|---|
| `/usr/bin/bash-guard` | Binary (Rust) |
| `/usr/bin/bashguard` | Alias of `bash-guard` (symlink): both names work the same |
| `/etc/bash-guard/config.toml` | Master configuration (generated at installation) |
| `/usr/share/bash-guard/bash-guard.bash` | Hook for interactive shells |
| `/usr/share/bash-guard/config.toml.default` | Reference copy of the default configuration |
| `/etc/profile.d/bash-guard.sh` | Loads the hook in login shells |
| `/usr/lib/systemd/system/bash-guard-purge.{service,timer}` | Daily purge |
| `/etc/cron.daily/bash-guard` | Daily purge without systemd |
| `/usr/share/bash-completion/completions/bash-guard` | Completion |
| `/usr/share/man/man1/bash-guard.1.gz` | Manual |
| `/usr/share/doc/bash-guard/` | `copyright` (including the licences of the dependencies), `changelog` |
| `/var/lib/bash-guard/trash/` | Recycle bin |

## Verify

Open a **new terminal** (shells that were already open do not load the hook) and run:

```bash
bash-guard status
```

It must show `This shell: ✔ protected`. A risk-free test:

```bash
touch /tmp/test.txt
rm /tmp/test.txt        # the warning appears → press ENTER (cancels)
ls /tmp/test.txt        # still there
```

### Completion

```text
$ bash-g<TAB>            →  bash-guard
$ bash-guard tr<TAB>     →  bash-guard trash
$ bash-guard trash <TAB> →  list restore info delete empty put purge setup path
```

## Upgrade

```bash
sudo apt update && sudo apt upgrade
```

Your configuration and your recycle bin are preserved.

## Uninstall

```bash
sudo apt remove bash-guard   # removes the program and the hook; KEEPS configuration and recycle bin
sudo apt purge bash-guard    # also deletes /etc/bash-guard and /var/lib/bash-guard (the recycle bin!)

# and, if you no longer want the repository:
sudo rm /etc/apt/sources.list.d/bash-guard.sources /etc/apt/keyrings/bash-guard-archive-keyring.gpg
sudo apt purge bash-guard-archive-keyring   # if you installed it
```

> ⚠️ Before `purge`, review the recycle bin (`sudo bash-guard trash list --all`) and restore what you
> need.
