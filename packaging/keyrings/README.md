# APT repository keyring

`bash-guard-archive-keyring.asc` contains the **public** OpenPGP key(s) that sign the bash-guard APT
repository (`Release` / `InRelease`) and the `SHA256SUMS` file of every release.

- It is packaged as `bash-guard-archive-keyring` (`/usr/share/keyrings/bash-guard-archive-keyring.gpg`)
  by `scripts/build-keyring-deb.sh`, and published next to the repository as
  `bash-guard-archive-keyring.{gpg,asc}`.
- During a key rotation it contains **both** the current and the next key.
- It must **never** contain private key material (the build refuses it).

Verify it with:

```bash
gpg --show-keys packaging/keyrings/bash-guard-archive-keyring.asc
```
