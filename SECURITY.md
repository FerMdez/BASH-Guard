# Security policy

## Supported versions

Only the **latest release** of bash-guard receives security fixes. Please upgrade before reporting:

```bash
sudo apt update && sudo apt install --only-upgrade bash-guard
```

## Reporting a vulnerability

**Do not open a public issue.** Report it privately through
[GitHub Security Advisories](https://github.com/FerMdez/BASH-Guard/security/advisories/new).

Please include the bash-guard version (`bash-guard --version`), the distribution and architecture,
the steps to reproduce and the impact you observed. You will receive an acknowledgement within
**7 days**; a fix and a coordinated disclosure date will be agreed with you.

## Scope

bash-guard is a **safety net against human mistakes** in interactive Bash sessions, not a security
boundary: bypassing it on purpose (`command rm`, `/usr/bin/rm`, another shell…) is documented,
expected behaviour. In scope, for example:

- privilege escalation or arbitrary file deletion through the recycle bin (`/var/lib/bash-guard`);
- a guarded command running **without** confirmation when it should have asked;
- any command executed by a *simulation* that modifies the system;
- problems in the Debian packaging or the maintainer scripts.

## Verifying releases

Release commits and tags are signed, and every release ships a `SHA256SUMS` file with a detached
OpenPGP signature made with the APT archive key. The APT repository (`Release` / `InRelease`) is
signed with the same key. See the [installation guide](https://github.com/FerMdez/BASH-Guard/wiki/Installation)
for the key fingerprints and the verification steps.
