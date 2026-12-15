# Usage

> 🌐 **Language:** English · [Español](ES-Uso.md)

## The basic flow

1. You type a command and press **ENTER**.
2. If the command is **not guarded** (`ls`, `cat`, `git`…) it runs normally: bash-guard is not even
   started.
3. If it **is guarded**, bash-guard analyses it (in milliseconds):
   - if that particular invocation is **not critical** (`systemctl status`, `apt update`, `rm` of a
     file that does not exist, `iptables -L`…), it runs without asking;
   - if it **is critical**, the warning card appears and your answer is awaited.
4. You answer:

| Key (en) | Key (es) | Action |
|---|---|---|
| `y` / `yes` | `s` / `si` / `sí` | **Run** the command exactly as typed |
| `n`, `no` or **ENTER** | `n`, `no` or **ENTER** | **Cancel**: nothing is executed. This is the **default** |
| `t` / `trash` | `p` / `papelera` | (deletions only) **Move to the recycle bin** instead of deleting |

Any other answer asks again. `Ctrl+C` or `Ctrl+D` also cancel.

> Both sets of keys work in both languages (`y` and `s` mean "yes"; `t` and `p` mean "trash").

### Exit status

| Result | `$?` |
|---|---|
| Executed | that of the command itself |
| Cancelled | `1` |
| Moved to the recycle bin | `0` |

This makes chaining safe: `rm data.db && echo deleted` prints nothing if you cancel.

## Risk levels

| Level | Meter | Colour | Examples |
|---|---|---|---|
| Low | `■■□□□` | cyan | `apt install`, `chmod 600 file`, `crontab -r` with an empty table |
| Medium | `■■■□□` | yellow | `rm file.txt`, `systemctl stop nginx`, `mv` that overwrites |
| High | `■■■■□` | orange | `rm -r project/`, `apt remove` with dependencies, `chmod -R` |
| Critical | `■■■■■` | red | `rm -rf /`, `iptables -F` over SSH, `mkfs`, `apt purge openssh-server`, `reboot` |

`general.min_risk` decides from which level a confirmation is required (see
[Configuration](Configuration.md)).

## Try without running: `explain`

```bash
bash-guard explain "rm -rf /var/www/html"
bash-guard explain "sudo apt purge openssh-server"
bash-guard explain "iptables -P INPUT DROP"
```

It shows the same card but **runs nothing** and does not ask. Useful to learn, to document
procedures or to check a new rule. Wildcards (`*.log`) are expanded as Bash would.

## With `sudo`

Commands run with `sudo` are analysed as well (`sudo rm -rf /srv/data`, `sudo -u postgres dropdb …`):
bash-guard understands the options of `sudo` (`-u`, `-E`, `-i`, `--`, `VAR=value`…) and analyses the
real command. The card is shown **before** `sudo` asks for the password.

If you choose **trash** on a `sudo rm`, the move is done as root (`sudo bash-guard trash put`) and the
item goes to **root's** recycle bin: recover it with `sudo bash-guard trash restore …`.

## Bypassing the check (on purpose)

| Way | Effect |
|---|---|
| `command rm file` | Standard Bash builtin: runs the real `rm`, without functions. **Always available.** |
| `/usr/bin/rm file` | Absolute path: does not go through bash-guard either |
| `\rm file` | Skips aliases, **not** functions: it *does* go through bash-guard |
| `BASH_GUARD=off rm file` | Skips the check once, **if** `general.allow_bypass = true`. Recorded in the audit log |
| `export BASH_GUARD=off` | Disables bash-guard in that session (same condition) |

**Scripts** (`bash script.sh`), **cron**, `ssh host command`, Ansible, etc. are **not affected**: the
hook is only loaded in **interactive** shells.

## Chained commands, pipes and subshells

Each command is analysed **when it is about to run**, with its arguments already expanded by Bash
(wildcards, variables, quotes):

```bash
rm *.log                     # analyses the real list of files
cd /tmp && rm -r cache       # asks when rm is reached
find . -name '*.tmp' | xargs rm   # xargs runs /usr/bin/rm directly: NOT intercepted
for f in *.bak; do rm "$f"; done  # asks for each file
```

> For large batches `rm *.bak` (a single question) or `command rm …` (if already reviewed) is more
> convenient.

If there is **no terminal** to ask (for example `echo | bash -i`), a critical command is
**cancelled** (fails safe) with a message on `stderr`.

## Aliases

Aliases keep working: `alias rm='rm -i'` is expanded first and then goes through bash-guard (which
also warns you that `rm` will ask as well).

## Shells that were already open

- The hook is loaded when the shell starts. After installing, open a new terminal.
- If you change the list of guarded commands, open shells reload it automatically after any
  `bash-guard …` command, or with `bash-guard reload`.
- To load it by hand in a shell: `source /usr/share/bash-guard/bash-guard.bash`.
