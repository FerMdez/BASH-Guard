# Releases & APT repository

> 🌐 **Language:** English · [Español](ES-Publicacion.md)

## Versioning policy

- bash-guard follows [Semantic Versioning](https://semver.org/): `MAJOR.MINOR.PATCH`.
  - **PATCH**: fixes, no behaviour changes.
  - **MINOR**: backwards-compatible features (new analyzers, new options).
  - **MAJOR**: incompatible changes (renamed configuration keys, different default behaviour…), always
    explained in the release notes.
- The version lives in a single place: `package.version` in `Cargo.toml`. Tags (`vX.Y.Z`), GitHub
  releases and Debian packages (`X.Y.Z-1`) derive from it.
- Pre-releases (`X.Y.Z-rc.N`) are published as GitHub *pre-releases* (package `X.Y.Z~rc.N-1`) and
  **never** in the `stable` suite of the APT repository.
- Every version has its section in
  [`CHANGELOG.md`](https://github.com/FerMdez/BASH-Guard/blob/master/CHANGELOG.md) (*Keep a
  Changelog* format), which is also used to generate `changelog.Debian`.

## What each release publishes

| Artifact | Where |
|---|---|
| **Signed** commit and tag `vX.Y.Z` (OpenPGP, *Verified* on GitHub) | Repository |
| `bash-guard_X.Y.Z-1_amd64.deb`, `bash-guard_X.Y.Z-1_arm64.deb` | Release + APT repository |
| `bash-guard-X.Y.Z-linux-{amd64,arm64}.tar.gz` (portable binary) | Release |
| `SHA256SUMS` + `SHA256SUMS.asc` (detached signature) | Release |
| `bash-guard-archive-keyring_<date>_all.deb` (only when the keys change) | APT repository |

Before being published, every version goes through:

1. unit tests, *clippy*, *shellcheck* and a smoke test of the binary;
2. a consistency check of the release metadata (`scripts/check-release.sh`) and a check that
   **every** statically linked dependency has a GPL-3.0-compatible licence
   (`scripts/third-party-licenses.sh --check`);
3. a **native** build on amd64 and on arm64 on Debian 12, with no `lintian` errors;
4. full life-cycle tests in clean **Debian 12, Debian 13 and Ubuntu 24.04** containers on both
   architectures: installation, **upgrade from the published version**, reinstallation, removal
   (keeping the configuration) and purge (no leftovers) (`scripts/test-deb-lifecycle.sh`).

If anything fails, **nothing is published**.

## The APT repository

URL: **<https://fermdez.github.io/BASH-Guard>** (suite `stable`, component `main`, architectures
`amd64` and `arm64`). Usage instructions in [Installation](Installation.md).

```text
https://fermdez.github.io/BASH-Guard/
├── dists/stable/{Release,InRelease,Release.gpg}        signed (SHA-256/SHA-512)
├── dists/stable/main/binary-{amd64,arm64}/Packages{,.gz,.xz}
├── pool/main/b/bash-guard/*.deb                        previous versions are kept
├── pool/main/b/bash-guard-archive-keyring/*.deb
├── bash-guard-archive-keyring.{gpg,asc}                public key for clients
└── index.html                                          instructions and fingerprints
```

- Published files are **immutable**: a published version never changes its content (if needed, a new
  revision is published).
- Previous versions are kept, so you can roll back: `sudo apt install bash-guard=1.0.0-1`.

## Signing keys and their rotation

| Key | Purpose |
|---|---|
| APT repository key | Signs `Release`/`InRelease` and `SHA256SUMS`. Distributed in `bash-guard-archive-keyring` |
| Maintainer key | Signs commits and tags (*Verified* on GitHub) |

Policy:

- Keys have an **expiry date** (2 years at most) and are **extended** at least 90 days in advance.
  An extended key is still the same key (same fingerprint): only its date changes.
- Replacing a key follows a transition period: first `bash-guard-archive-keyring` is published with
  **both the old and the new key**, the repository is signed with **both** for at least one release
  cycle and, finally, the old one is retired.
- If you install `bash-guard-archive-keyring` and use it in `Signed-By` (see
  [Installation](Installation.md#automatic-key-rotation-optional-recommended)), all of this is
  transparent to you.
- If a key were compromised, its revocation certificate would be published, announced in the
  repository and on the website, and everything would be re-signed with a new key.

## Checks

```bash
curl -s https://fermdez.github.io/BASH-Guard/dists/stable/InRelease | head
apt-cache policy bash-guard
```

| `apt update` error | Cause / fix |
|---|---|
| `NO_PUBKEY …` | The key is missing from the `Signed-By` path, or the path is misspelled |
| `The following signatures were invalid: EXPKEYSIG …` | Your copy of the key expired: download it again (step 1 of [Installation](Installation.md)) or install `bash-guard-archive-keyring` |
| `The repository … is not signed` | The URL is not the official repository |
| `404 Not Found` | Wrong URL or suite (`stable`) |
| `Conflicting values set for option Signed-By` | You have both `bash-guard.list` and `bash-guard.sources`: delete one |

## Publishing your own repository

If you maintain a modified version, the same scripts work for you:

```bash
scripts/build-deb.sh --arch all
scripts/build-keyring-deb.sh my-public-key.asc
scripts/build-apt-repo.sh ./apt-repo <YOUR_KEY_ID>
# Upload ./apt-repo to any static web server (nginx, S3, GitHub Pages…)
```

`build-apt-repo.sh` generates `Packages{,.gz,.xz}` and `Release` (SHA-256 and SHA-512), signs it
(`Release.gpg` + `InRelease`) with one or more keys and exports the public keyring.

## Alternatives

| Option | Notes |
|---|---|
| **Launchpad PPA** (Ubuntu) | Requires a source package (`debian/` with debhelper) and **offline** builds (crate vendoring: `cargo vendor`) |
| **Official Debian** | Requires a sponsoring *Debian Developer* and packaging every Rust crate in Debian; a long process |
| **aptly / reprepro** | Tools for large repositories with several distributions |
