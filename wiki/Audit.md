# Audit

> 🌐 **Language:** English · [Español](ES-Auditoria.md)

Every decision about a critical command is logged to **syslog** (facility `authpriv`, tag
`bash-guard`), so it ends up in journald and in `/var/log/auth.log`:

```bash
journalctl -t bash-guard
journalctl -t bash-guard --since today
sudo grep bash-guard /var/log/auth.log
```

Example:

```text
Dec 14 14:25:38 nas01 bash-guard[41234]: decision=trash risk=high category=delete user="admin" tty=/dev/pts/0 cwd="/srv/web" ssh_from=203.0.113.5 cmd="rm -r project notes.txt"
Dec 14 14:31:02 nas01 bash-guard[41301]: decision=cancel risk=critical category=firewall user="root (sudo from admin)" tty=/dev/pts/0 cwd="/root" ssh_from=203.0.113.5 cmd="sudo iptables -F"
Dec 15 03:12:44 nas01 bash-guard[992]: purge: 4 items older than 30 days deleted (1.2 GiB)
```

| Field | Values |
|---|---|
| `decision` | `run`, `cancel`, `trash`, `trash-failed`, `bypass` (BASH_GUARD=off), `cancel-notty` (no terminal) |
| `risk` | `low`, `medium`, `high`, `critical` |
| `category` | category of the command |
| `user` | effective user (and who used `sudo`) |
| `tty`, `cwd`, `ssh_from` | terminal, directory and SSH origin |
| `cmd` | command line as it would be executed |

Disable it: `sudo bash-guard config set audit.syslog false`.

> Non-critical commands are **not** logged (bash-guard is not a *keylogger*).
