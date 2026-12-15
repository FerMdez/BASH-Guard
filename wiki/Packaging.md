# Debian packaging

> 🌐 **Language:** English · [Español](ES-Empaquetado.md)

The package is built with **`scripts/build-deb.sh`**, which uses `dpkg-deb` directly (neither
`debhelper` nor `cargo-deb` are required).

```bash
scripts/build-deb.sh                     # build + package for the local architecture
scripts/build-deb.sh --no-build          # reuse target/release
scripts/build-deb.sh --arch arm64        # cross-compile for arm64 (target derived)
scripts/build-deb.sh --arch amd64        # cross-compile for amd64 from an ARM machine
scripts/build-deb.sh --arch all          # amd64 + arm64 (same as --arch amd64,arm64)
scripts/build-deb.sh --target aarch64-unknown-linux-gnu   # architecture derived from the target
DEB_REVISION=2 scripts/build-deb.sh      # bash-guard_1.0.0-2_<arch>.deb
DEB_MAINTAINER="Name <mail@domain>" scripts/build-deb.sh
BG_STRICT=1 scripts/build-deb.sh         # release mode: any warning is an error
```

Requirements: `cargo`, `dpkg-dev`, `binutils` (`readelf`) and `jq` (for the `copyright` file).

## Multi-architecture

| Debian | Rust target | Cross linker | Support |
|---|---|---|---|
| `amd64` | `x86_64-unknown-linux-gnu` | `x86_64-linux-gnu-gcc` | official |
| `arm64` | `aarch64-unknown-linux-gnu` | `aarch64-linux-gnu-gcc` | official |
| `armhf` | `armv7-unknown-linux-gnueabihf` | `arm-linux-gnueabihf-gcc` | best effort |
| `i386` | `i686-unknown-linux-gnu` | `i686-linux-gnu-gcc` | best effort |
| `riscv64` | `riscv64gc-unknown-linux-gnu` | `riscv64-linux-gnu-gcc` | best effort |

When the requested architecture is not the host's, the script:

1. derives the Rust target (and adds it with `rustup target add` if `rustup` is available);
2. sets `CARGO_TARGET_<TRIPLE>_LINKER` to `<triple>-gcc` unless you did;
3. checks with `readelf` that the binary has the right architecture before packaging it;
4. computes the **exact** dependencies by reading the ELF file itself (minimum glibc and
   `libgcc-s1` versions from the symbols used), since `dpkg-shlibdeps` only works for the host
   architecture.

The code contains nothing x86-specific: it only uses the `libc` API with portable types (`c_char`,
`time_t`…), so it behaves the same on amd64 and arm64.

> There is no `Architecture: all` bash-guard package because it contains a compiled binary. The only
> `all` package of the project is `bash-guard-archive-keyring` (public keys only).

## Related repository layout

```text
packaging/
├── config/config.toml                 template of the master configuration (also embedded in the binary)
├── shell/bash-guard.bash              hook for interactive shells
├── shell/profile.sh                   → /etc/profile.d/bash-guard.sh
├── completion/bash-guard              completion
├── systemd/bash-guard-purge.service   daily purge (oneshot, sandboxed)
├── systemd/bash-guard-purge.timer
├── cron/bash-guard                    → /etc/cron.daily/bash-guard (when there is no systemd)
├── man/bash-guard.1                   man page
├── debian/{postinst,prerm,postrm}     maintainer scripts
├── keyrings/                          public key of the APT repository
└── lintian-overrides.txt              justified lintian tags
scripts/
├── build-deb.sh                       binary package (amd64/arm64/…)
├── build-keyring-deb.sh               bash-guard-archive-keyring package (all)
├── build-apt-repo.sh                  signed APT repository
├── third-party-licenses.sh            licences of the linked crates (check + DEP-5)
├── check-release.sh                   consistency of version, CHANGELOG, man page, licence
├── smoke-test.sh                      quick test of the binary without installing it
└── test-deb-lifecycle.sh              install/upgrade/remove/purge in a clean container
```

## What `build-deb.sh` does

1. Reads the version from `Cargo.toml` (a pre-release `1.2.0-rc.1` becomes `1.2.0~rc.1`, which
   Debian sorts **before** `1.2.0`).
2. `cargo build --release --locked`.
3. Stages the tree in `target/deb/<package>/` with the right permissions (`install -m`).
4. Documentation according to the *Debian Policy* (§12.5, §12.7): compressed man page and
   `README`, machine-readable DEP-5 `copyright` **including every statically linked Rust crate** and
   its licence, `changelog.gz` (upstream) and `changelog.Debian.gz` generated from `CHANGELOG.md`.
5. Declares the `conffiles` (`/etc/profile.d/bash-guard.sh`, `/etc/cron.daily/bash-guard`).
6. Computes dependencies (`dpkg-shlibdeps` or ELF inspection) + `bash (>= 4.4)` +
   `init-system-helpers` (for `deb-systemd-helper`).
7. Writes `DEBIAN/control` (section `admin`, `Recommends: bash-completion, bash-guard-archive-keyring`)
   and `DEBIAN/md5sums`.
8. Reproducible timestamps (`SOURCE_DATE_EPOCH` = date of the last commit).
9. `dpkg-deb --root-owner-group -Zxz --build` → `dist/`.

### Third-party licences

```bash
scripts/third-party-licenses.sh --list    # crates included in the binary
scripts/third-party-licenses.sh --check   # fails if any of them is not GPL-3.0 compatible
```

Only crates that end up **inside** the binary are considered (neither build-time crates nor
procedural macros). The list of accepted licences is in the script itself.

### Why is `config.toml` not a *conffile*?

Because its content depends on the system (detected language). `postinst` creates it with
`bash-guard __install` **only if it does not exist**, so upgrades never overwrite the administrator's
changes. `apt purge` removes it explicitly in `postrm`.

## Maintainer scripts

| Script | When | Actions |
|---|---|---|
| `postinst configure` | install / upgrade | `bash-guard __install` (configuration + recycle bin); block in `/etc/bash.bashrc` (idempotent, delimited by `# >>> bash-guard >>>`); enables the timer with `deb-systemd-helper` (respecting an administrator who disabled it) |
| `prerm remove` | before removal | stops the timer |
| `postrm remove` | after removal | removes the block from `/etc/bash.bashrc` |
| `postrm purge` | `apt purge` | also forgets the timer state and deletes `/var/lib/bash-guard` (recycle bin) and `/etc/bash-guard` |

The scripts are `#!/bin/sh` with `set -e`, idempotent, and `postrm` only uses tools from *Essential*
packages (`grep`, `sed`, coreutils), as required by the *Policy* (§6, §7.2).

## Checking the package

```bash
dpkg-deb --info dist/bash-guard_*.deb
dpkg-deb --contents dist/bash-guard_*.deb
lintian --suppress-tags-from-file packaging/lintian-overrides.txt dist/bash-guard_*.deb

# Full life cycle in clean containers (install, reinstall, remove keeping
# the configuration, reinstall, purge without leftovers)
for img in debian:12 debian:13 ubuntu:24.04; do
  docker run --rm -v "$PWD":/src -w /src "$img" \
    scripts/test-deb-lifecycle.sh dist/bash-guard_*_$(dpkg --print-architecture).deb
done

# …including the upgrade from the version published in the APT repository
docker run --rm -v "$PWD":/src -w /src debian:12 scripts/test-deb-lifecycle.sh \
  dist/bash-guard_*_amd64.deb --from-repo https://fermdez.github.io/BASH-Guard \
  packaging/keyrings/bash-guard-archive-keyring.asc
```

## Versioning

1. Change `version` in `Cargo.toml` (SemVer).
2. Add the `## [X.Y.Z] - YYYY-MM-DD` section to `CHANGELOG.md`.
3. Update the date/version in `packaging/man/bash-guard.1`.
4. `cargo build` (updates `Cargo.lock`) and `scripts/check-release.sh` → see
   [Releases & APT repository](Releases.md).
