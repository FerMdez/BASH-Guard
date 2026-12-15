# Building step by step

> 🌐 **Language:** English · [Español](ES-Compilacion.md)

## 1. Prepare the environment

### Option A — Rust from the distribution (Debian/Ubuntu)

```bash
sudo apt update
sudo apt install -y cargo rustc build-essential dpkg-dev jq git
cargo --version     # Rust ≥ 1.85 is required
```

### Option B — rustup (latest version)

```bash
sudo apt install -y build-essential dpkg-dev jq git curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

> **Windows + WSL**: everything works inside WSL (Ubuntu). Clone the repository on the Linux
> filesystem (`/home/user/…`), not on `/mnt/c`, so that builds are fast.

## 2. Get the code

```bash
git clone https://github.com/FerMdez/BASH-Guard.git
cd BASH-Guard
```

## 3. Build

```bash
cargo build                # debug → target/debug/bash-guard
cargo build --release      # optimised (LTO, strip) → target/release/bash-guard (~2 MB)
```

## 4. Tests

```bash
cargo test
scripts/smoke-test.sh      # quick end-to-end test of the release binary (no installation)
```

They cover: option parsing, `sudo`, `chmod` computation, APT simulation, configuration (valid
template, comment-preserving edits, missing keys), recycle bin (put, list, restore, conflicts, purge,
malicious IDs, cross-filesystem copy), Unicode text widths, languages…

## 5. Try it without installing

```bash
# Temporary configuration and recycle bin (they do not touch the system)
mkdir -p /tmp/bg/trash && chmod 1777 /tmp/bg/trash
sed 's#/var/lib/bash-guard/trash#/tmp/bg/trash#' packaging/config/config.toml > /tmp/bg/config.toml
export BASH_GUARD_CONFIG=/tmp/bg/config.toml

./target/release/bash-guard --help
./target/release/bash-guard explain "rm -rf /etc"

# Interactive shell with the hook loaded
bash --rcfile <(echo 'PS1="(bg) \$ "'; ./target/release/bash-guard init bash) -i
(bg) $ touch x && rm x          # the warning appears
(bg) $ exit
```

## 6. Build the package

```bash
scripts/build-deb.sh
# → dist/bash-guard_1.0.0-1_amd64.deb (or _arm64.deb on an ARM64 machine)
sudo apt install ./dist/bash-guard_1.0.0-1_$(dpkg --print-architecture).deb
```

See [Packaging](Packaging.md).

## 7. Multi-architecture: amd64 and arm64

bash-guard works the same on **amd64** (x86_64) and **arm64** (aarch64: Raspberry Pi 3/4/5 with a
64-bit OS, ARM NAS, AWS Graviton, Ampere…). On an ARM64 machine just follow the previous steps: it
builds natively and produces `bash-guard_<version>_arm64.deb`.

### Cross-compiling amd64 → arm64

```bash
rustup target add aarch64-unknown-linux-gnu     # requires rustup (Option B)
sudo apt install -y gcc-aarch64-linux-gnu
scripts/build-deb.sh --arch arm64               # target and linker are configured automatically
```

### Cross-compiling arm64 → amd64

```bash
rustup target add x86_64-unknown-linux-gnu
sudo apt install -y gcc-x86-64-linux-gnu
scripts/build-deb.sh --arch amd64
```

### Both at once

```bash
scripts/build-deb.sh --arch all                 # → dist/*_amd64.deb and dist/*_arm64.deb
```

Testing the ARM binary on an x86 PC (optional):

```bash
sudo apt install -y qemu-user
qemu-aarch64 -L /usr/aarch64-linux-gnu target/aarch64-unknown-linux-gnu/release/bash-guard --help
```

(Official releases are built and tested **natively** on amd64 and arm64, see
[Releases & APT repository](Releases.md).)

## 8. Compatibility with older distributions

The `.deb` depends on the glibc version it is built with. Official packages are built on **Debian
12** (glibc 2.36), so they work on Debian 12+ and Ubuntu 24.04+. For older systems (e.g. Ubuntu
22.04, glibc 2.35), build on that same distribution or in a container of the oldest one you need:

```bash
docker run --rm -v "$PWD":/src -w /src rust:1-bullseye bash -c \
  'apt-get update && apt-get install -y dpkg-dev jq && scripts/build-deb.sh'
```

## Known issues

### `error: the compiler unexpectedly panicked` (ICE) with the distribution's rustc

Some distribution builds of rustc (e.g. 1.93 on Ubuntu 26.04) may fail when **displaying** certain
long diagnostics. It is not a bug in the code. Workarounds:

```bash
cargo build --message-format=short     # used by scripts/build-deb.sh
# or
RUSTFLAGS="--diagnostic-width=200" cargo build
# or use rustup (Option B)
```

### Files with Windows line endings (CRLF)

If you edit on Windows, `.gitattributes` enforces LF. If you copied files by hand:

```bash
sed -i 's/\r$//' scripts/*.sh packaging/debian/* packaging/shell/*
```
