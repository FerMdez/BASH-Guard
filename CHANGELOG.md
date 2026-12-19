# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.2.0] - 2026-12-19

### Security
- Hardened the user/group lookups (`getpwuid_r`, `getpwnam_r`, `getgrgid_r`, `getgrnam_r`):
  the libc return code is now checked, the result pointer is validated against the local
  buffer instead of being dereferenced, and NULL string fields are handled safely. Fixes the
  CodeQL alert `rust/access-invalid-pointer` (CWE-476 / CWE-825). No functional changes for
  valid users and groups.

## [1.1.1] - 2026-12-19

### Changed
- Dependencies refreshed to their latest stable releases: `toml_edit` 0.25.22 (the rest of the
  dependency tree — `libc`, `serde`, `serde_json`, `toml` and transitive crates — was already
  current). No functional changes.


## [1.1.0] - 2026-12-16

### Added
- New `bashguard` command: an alias of `bash-guard` (symlink `/usr/bin/bashguard`) that accepts
  exactly the same commands and options. The man page (`man bashguard`), the Bash completion and
  the portable `.tar.gz` include the alias too.

## [1.0.0] - 2026-12-14

First public release.

### Added
- Interactive Bash hook that intercepts guarded commands (including through `sudo`) after ENTER.
- Warning card: action, simulation, risk level, warnings, tips; default answer **No**.
- Analyzers for 15 categories: delete, firewall, network, packages, services, power, disks,
  permissions, users, processes, overwrite/move, configuration files, cron, containers/VMs, system.
- Real, read-only simulations: `apt-get -s`, `find` without `-delete`, `sed` preview, directory
  scans, mounts, dependent systemd units, SSH lock-out detection.
- Recycle bin with per-user private folders, restore/info/delete/empty/purge, daily purge
  (systemd timer or cron) after `trash.retention_days` (30 by default).
- Master configuration `/etc/bash-guard/config.toml` with validated, comment-preserving editing
  (`config get/set/edit/validate/reset`, `rules add/remove/enable/disable`, custom rules).
- English / Spanish interface, Spanish selected automatically when the system locale is Spanish.
- `--help`, `-h`, `help`, man page, Bash completion.
- Audit trail in syslog (`journalctl -t bash-guard`).
- Multi-architecture support: **amd64** and **arm64** packages, built and tested natively.
- Default `essential_packages` include arm64 bootloaders and kernels (grub-efi-arm64,
  flash-kernel, u-boot-rpi, raspi-firmware, linux-image-arm64, linux-image-raspi…).
- Signed APT repository (`stable main`, deb822 `Signed-By`) and the
  `bash-guard-archive-keyring` package, so key extensions and rotations reach users through
  `apt upgrade`.
- Release assets: `.deb` and portable `.tar.gz` per architecture, plus `SHA256SUMS` with a detached
  OpenPGP signature.
- Debian packaging that follows the Debian Policy: machine-readable `copyright` covering every
  statically linked Rust crate, `changelog.Debian` generated from this file, `md5sums`, exact
  shared-library dependencies, reproducible builds (`SOURCE_DATE_EPOCH`), lintian-clean, systemd
  timer handled with `deb-systemd-helper`.
- Packaging tools: `scripts/build-deb.sh --arch <arch>|all` (derives the Rust target, configures the
  cross linker and verifies the ELF machine), `scripts/build-apt-repo.sh`,
  `scripts/build-keyring-deb.sh`, `scripts/third-party-licenses.sh`, `scripts/check-release.sh`,
  `scripts/smoke-test.sh` and `scripts/test-deb-lifecycle.sh` (install, upgrade, remove,
  reinstall and purge in a clean container).

[Unreleased]: https://github.com/FerMdez/BASH-Guard/compare/v1.2.0...HEAD
[1.2.0]: https://github.com/FerMdez/BASH-Guard/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/FerMdez/BASH-Guard/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/FerMdez/BASH-Guard/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/FerMdez/BASH-Guard/releases/tag/v1.0.0
