# CLI reference

> 🌐 **Language:** English · [Español](ES-Referencia-CLI.md)

```text
bash-guard <command> [options]
bashguard <command> [options]     # alias, identical behaviour
```

> [!NOTE]  
> `bashguard` (no hyphen) is an alias of `bash-guard`: every command below works with either name.

## Help and information

| Command | Description |
|---|---|
| `bash-guard`, `bash-guard help`, `-h`, `--help` | General help |
| `bash-guard help trash` / `config` / `rules` | Help on a topic |
| `bash-guard version`, `-V`, `--version` | Version |
| `bash-guard status` | Status: protection (system and current shell), hook, configuration, recycle bin, scheduled purge |
| `man bash-guard` | Manual page |

## Analysis

| Command | Description |
|---|---|
| `bash-guard explain "<command line>"` | Shows the warning **without running anything**. Accepts `sudo …` and wildcards |

## Rules

| Command | Description |
|---|---|
| `bash-guard rules [list]` | Categories, guarded commands and custom rules |
| `sudo bash-guard rules add <category> <cmd>...` | Guard commands (creates the category if needed) |
| `sudo bash-guard rules remove <cmd>...` | Stop guarding commands |
| `sudo bash-guard rules enable <category>` | Enable a category |
| `sudo bash-guard rules disable <category>` | Disable a category |

## Recycle bin

| Command | Description |
|---|---|
| `bash-guard trash [list] [--all]` | List (root + `--all`: every user) |
| `bash-guard trash restore <ref>... [--to <path>]` | Restore |
| `bash-guard trash info <ref>` | Details |
| `bash-guard trash delete <ref>... [-y]` | Delete permanently |
| `bash-guard trash empty [--all] [-y]` | Empty |
| `bash-guard trash put <path>...` | Send to the recycle bin by hand |
| `bash-guard trash purge [--days N] [--quiet]` | Purge expired items (what the daily job does) |
| `sudo bash-guard trash setup` | Create the directory with mode `1777` |
| `bash-guard trash path` | Path of your private folder |

`<ref>` = list number · ID · unique ID prefix · original path · file name.

## Configuration

| Command | Description |
|---|---|
| `bash-guard config [show]` | Show the file |
| `bash-guard config path` | Path of the file |
| `sudo bash-guard config edit` | Edit with validation and atomic save |
| `bash-guard config get <key>` | Read (e.g. `trash.retention_days`) |
| `sudo bash-guard config set <key> <value>` | Change (keeps comments). Lists: `a,b,c` or `["a","b"]` |
| `bash-guard config validate` | Validate |
| `sudo bash-guard config reset` | Defaults (with a `.bak` copy) |
| `bash-guard lang` | Show the language |
| `sudo bash-guard lang en\|es` | Change the language |
| `sudo bash-guard enable` | Enable the protection system-wide |
| `sudo bash-guard disable [-y]` | Disable it (asks) |
| `bash-guard reload` | Reload the list of commands in the current shell |

## Internal use

| Command | Description |
|---|---|
| `bash-guard check [--sudo] -- <cmd> <args>...` | Used by the hook. Exit codes: `0` run · `1` cancelled · `2` handled (recycle bin) · `3` recycle bin failure |
| `bash-guard init bash` | Generates the Bash code of the hook |
| `bash-guard __complete <what>` | Data for completion |
| `bash-guard __install` | Used by `postinst` (initial configuration + recycle bin) |

## Environment variables

| Variable | Effect |
|---|---|
| `BASH_GUARD=off` | Skip the check (if `allow_bypass = true`) |
| `BASH_GUARD_NO_HOOK=1` | Do not load the hook (must be set before `/etc/bash.bashrc`) |
| `BASH_GUARD_CONFIG=/path` | Alternative configuration file (testing) |
| `NO_COLOR=1` | No colours |
| `VISUAL`, `EDITOR` | Editor for `config edit` |
