# Recycle bin

> 🌐 **Language:** English · [Español](ES-Papelera.md)

When a command is about to **delete files or directories** (`rm`, `rmdir`, `unlink`), the card offers
a third option besides `y/N`:

```text
│      [t] Trash — instead of deleting, MOVE the items to the bash-guard
│          recycle bin (/var/lib/bash-guard/trash). You can recover them with
│          `bash-guard trash restore` for 30 days; after that they are deleted
│          automatically.
╰─▶ Continue? [y/N/t]: t
  ♻ Moving to the recycle bin instead of deleting…

  ♻ /srv/web/project   → 20261214-142538-92cc  (2.3 GiB)
  ♻ /srv/web/notes.txt → 20261214-142538-39e7  (9 B)

  ℹ 2 item(s) in the recycle bin for 30 days. To recover: bash-guard trash list
```

The original command (`rm`) is **not executed**: the items are **moved** intact (with permissions,
owner and timestamps).

## Layout

```text
/var/lib/bash-guard/trash/            root:root  1777   (like /tmp)
├── 1000/                             admin      0700   (private folder of each user, by UID)
│   ├── files/20261214-142538-92cc/   the moved directory, as it was
│   └── info/20261214-142538-92cc.json
└── 0/                                root       0700   (what was deleted with sudo)
```

Every `info/*.json` stores: original path, deletion date, size, type, user, UID and the command that
triggered it.

- Nobody can see or touch another user's recycle bin (except root).
- Moving within the same filesystem is instantaneous (`rename`). If the file is on another disk, it
  is **copied** and then the original is deleted; if the copy fails, **the original is not touched**.
- The recycle bin is not offered for: the recycle bin itself, mount points, `/`, or items larger
  than `trash.max_item_size_mb` (if configured).

## Management

```bash
bash-guard trash list                 # your items (1 is the most recent)
sudo bash-guard trash list --all      # those of every user (root)
bash-guard trash info 1               # details
bash-guard trash restore 1            # restore the most recent one to its original path
bash-guard trash restore 20261214-142538-92cc --to ~/recovered/
bash-guard trash restore notes.txt    # also by name or original path
bash-guard trash delete 2             # delete permanently (asks)
bash-guard trash empty                # empty your recycle bin (asks; -y to skip the question)
bash-guard trash put old.log          # send something to the recycle bin by hand
```

`<ref>` can be: list number, full ID, unique ID prefix, original path or file name.

If something already exists at the original path when restoring, bash-guard **does not overwrite
it**: use `--to`.

```text
  #  ID                    DELETED           EXPIRES     SIZE     ORIGINAL PATH
  ──────────────────────────────────────────────────────────────────────────────
  1  20261214-142538-39e7  2026-12-14 14:25  in 29 days  9 B      /srv/web/notes.txt
  2  20261214-142538-92cc  2026-12-14 14:25  in 29 days  2.3 GiB  /srv/web/project/
```

## Automatic purge

A daily scheduled job permanently deletes the items older than **`trash.retention_days`** days (30
by default):

| System | Mechanism |
|---|---|
| With systemd | `bash-guard-purge.timer` → `bash-guard-purge.service` → `bash-guard trash purge --quiet` |
| Without systemd | `/etc/cron.daily/bash-guard` |

```bash
systemctl list-timers bash-guard-purge.timer    # next run
sudo bash-guard trash purge                      # purge now (same as the job)
sudo bash-guard trash purge --days 7             # purge now what is older than 7 days
journalctl -t bash-guard | grep purge            # history
```

Changing the retention (immediate effect, also on the next purge):

```bash
sudo bash-guard config set trash.retention_days 15
```

## Changing the location

If `/var` is small, point the recycle bin to another disk:

```bash
sudo bash-guard config set trash.dir /srv/bash-guard-trash
sudo bash-guard trash setup         # creates it with the right permissions
```

> Tip: put it on the **same filesystem** as the data you usually delete, so that moving is
> instantaneous and takes no extra space.

If you use another path with systemd, also add a *drop-in* for the purge
(`sudo systemctl edit bash-guard-purge.service`):

```ini
[Service]
ReadWritePaths=/srv/bash-guard-trash
[Unit]
ConditionPathIsDirectory=
```

## Disk space

What is in the recycle bin **still takes space**. Keep an eye on it with `bash-guard status` and,
if needed, `bash-guard trash empty` or a shorter retention.
