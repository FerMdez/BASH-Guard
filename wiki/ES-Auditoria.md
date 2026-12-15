# Auditoría

> 🌐 **Idioma:** Español · [English](Audit.md)

Cada decisión sobre un comando crítico se registra en **syslog** (facilidad `authpriv`, etiqueta
`bash-guard`), por lo que queda en journald y en `/var/log/auth.log`:

```bash
journalctl -t bash-guard
journalctl -t bash-guard --since today
sudo grep bash-guard /var/log/auth.log
```

Ejemplo:

```text
dic 14 14:25:38 nas01 bash-guard[41234]: decision=trash risk=high category=delete user="admin" tty=/dev/pts/0 cwd="/srv/web" ssh_from=203.0.113.5 cmd="rm -r proyecto notas.txt"
dic 14 14:31:02 nas01 bash-guard[41301]: decision=cancel risk=critical category=firewall user="root (sudo from admin)" tty=/dev/pts/0 cwd="/root" ssh_from=203.0.113.5 cmd="sudo iptables -F"
dic 15 03:12:44 nas01 bash-guard[992]: purge: 4 items older than 30 days deleted (1.2 GiB)
```

| Campo | Valores |
|---|---|
| `decision` | `run`, `cancel`, `trash`, `trash-failed`, `bypass` (BASH_GUARD=off), `cancel-notty` (sin terminal) |
| `risk` | `low`, `medium`, `high`, `critical` |
| `category` | categoría del comando |
| `user` | usuario efectivo (y quién usó `sudo`) |
| `tty`, `cwd`, `ssh_from` | terminal, directorio y origen SSH |
| `cmd` | línea de comando tal como se ejecutaría |

Desactivar: `sudo bash-guard config set audit.syslog false`.

> Los comandos que no son críticos **no** se registran (bash-guard no es un *keylogger*).
