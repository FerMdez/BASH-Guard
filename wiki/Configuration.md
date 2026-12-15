# Configuration

> 🌐 **Language:** English · [Español](ES-Configuracion.md)

Everything is configured in a single **master file**:

```text
/etc/bash-guard/config.toml
```

It is TOML, commented, and generated at installation. Changes take **effect immediately** on the
following commands (there is no daemon to restart).

## Ways to edit it

| Command | Purpose |
|---|---|
| `sudo bash-guard config edit` | Opens `$VISUAL` / `$EDITOR` (or `nano`/`vi`) on a copy; **validates** it when saved and only then installs it atomically. If there are errors, lets you fix them or discard |
| `sudo bash-guard config set <key> <value>` | Changes a value **preserving comments** and formatting |
| `bash-guard config get <key>` | Reads a value |
| `bash-guard config show` | Shows the file |
| `bash-guard config validate` | Checks for errors |
| `sudo bash-guard config reset` | Back to the defaults (keeps a `.bak` copy) |
| `sudo nano /etc/bash-guard/config.toml` | Also fine; then run `bash-guard config validate` |

If the file has an error, bash-guard **is not disabled**: it warns and uses the default values.

Keys missing from your file take their default value (useful after upgrading to a version with new
options).

## `[general]`

| Key | Default | Values | Description |
|---|---|---|---|
| `enabled` | `true` | bool | Master switch. Also `sudo bash-guard enable` / `disable` |
| `language` | `"en"` (`"es"` if the system is in Spanish) | `"en"`, `"es"` | Language of every message |
| `color` | `"auto"` | `auto`, `always`, `never` | `auto` honours `NO_COLOR` and `TERM=dumb` |
| `unicode` | `true` | bool | Unicode symbols and boxes; `false` uses ASCII (old consoles, serial) |
| `min_risk` | `"low"` | `low`, `medium`, `high`, `critical` | Minimum level that asks for confirmation |
| `prompt_timeout` | `0` | seconds | Cancels if there is no answer in that time (`0` = wait forever) |
| `allow_bypass` | `true` | bool | Allows `BASH_GUARD=off command`. Set it to `false` on shared servers |
| `ssh_lockout_check` | `true` | bool | Detects changes that may cut your SSH session |

## `[trash]`

| Key | Default | Description |
|---|---|---|
| `enabled` | `true` | Offer the "trash" option on deletions |
| `dir` | `"/var/lib/bash-guard/trash"` | Location (see [Recycle bin](Recycle-Bin.md)) |
| `retention_days` | `30` | Days before the permanent purge |
| `max_item_size_mb` | `0` | Do not offer the recycle bin for larger items (MiB). `0` = no limit |

## `[audit]`

| Key | Default | Description |
|---|---|---|
| `syslog` | `true` | Log every decision to syslog (`journalctl -t bash-guard`) |

## `[rules]`

| Key | Description |
|---|---|
| `protected_paths` | **Exact** paths whose deletion, move or permission change is **critical** (`/`, `/etc`, `/usr`, `/home`…). Home directories `/home/<user>` are also protected |
| `critical_config_paths` | Directories whose content is critical configuration (`/etc`, `/boot`…): editing, overwriting, `sed -i`, `tee`… |
| `ignore_paths` | Glob patterns: if **every** target of a deletion matches, no question is asked. E.g. `["/tmp/*", "/home/*/scratch/*"]` |
| `essential_packages` | Packages whose removal is **critical** |
| `critical_services` | Services whose stop/restart/disable is **critical** |

## `[categories.<name>]`

Each category groups commands that share an analyzer:

```toml
[categories.delete]
enabled = true
commands = ["rm", "rmdir", "unlink", "shred", "wipe", "srm", "find"]
```

- `enabled = false` disables the whole category.
- Removing a name from `commands` stops guarding it.
- Adding a name guards it; if the category's analyzer does not know it, a **generic warning** (with
  the full command) is shown and confirmation is requested.
- Wildcards are allowed: `"mkfs.*"`.
- You can create new categories: `[categories.my_tools]`.

More convenient from the command line:

```bash
sudo bash-guard rules add packages composer npm
sudo bash-guard rules remove find
sudo bash-guard rules disable containers
bash-guard rules
```

See the complete list in [Categories & rules](Categories-and-Rules.md).

## `[[custom]]` — custom rules

For your own critical actions, with your message and your risk level:

```toml
[[custom]]
command = "git"
subcommands = ["push --force", "reset --hard", "clean"]
risk = "high"
message_en = "Rewrites or discards Git history / uncommitted work."
message_es = "Reescribe o descarta historial de Git / trabajo sin confirmar."

[[custom]]
command = "mysql"
subcommands = []            # any use
risk = "medium"
message_en = "PRODUCTION database console."

[[custom]]
command = "zfs"
subcommands = ["destroy"]
risk = "critical"
message_en = "Remember: the snapshots of this NAS have no off-site copy."
```

Matching rules for `subcommands`: the first word must be the first non-option argument, and the
remaining words must appear in any position. `"push --force"` matches
`git push origin main --force`.

If the command already has an analyzer, the rule **raises** the risk and **adds** your message as a
warning.

## Example profiles

**Strict shared server**
```toml
[general]
allow_bypass = false
min_risk = "low"
prompt_timeout = 120
```

**Only the serious stuff (expert administrators)**
```toml
[general]
min_risk = "high"
```

**NAS with plenty of space on another disk**
```toml
[trash]
dir = "/mnt/data/.bash-guard-trash"
retention_days = 60
```
