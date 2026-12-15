# Categories & rules

> 🌐 **Language:** English · [Español](ES-Categorias-y-reglas.md)

bash-guard is not just a list of names: each category has an **analyzer** that understands the
command's options and decides whether **that particular invocation** is critical. So
`systemctl status` never asks, but `systemctl stop ssh` does (and warns you if you are connected
over SSH).

Check the active list on your system with `bash-guard rules`.

## delete — Deletion
`rm rmdir unlink shred wipe srm find`

| Asks when… | Simulation |
|---|---|
| Some target **exists** | For each item: type, size, lines, date, owner. Directories with `-r`: number of files/folders, total size, the 3 largest, Git repositories inside, **filesystems mounted inside** |
| `find … -delete` / `-exec rm` | Runs the same `find` replacing the action with `-print` and shows **the real matches** |

Warnings: protected paths, `/` and `--no-preserve-root`, mount points, your current directory inside,
hard links, insufficient permissions, the recycle bin itself. **Offers the recycle bin** (`rm`,
`rmdir`, `unlink`). `shred`/`wipe` warn that it is irreversible even for forensic tools.

Does not ask: non-existent targets, `--help`, paths in `ignore_paths`, `rm dir` without `-r` (it
would delete nothing).

## firewall — Firewall
`iptables ip6tables iptables-nft iptables-legacy iptables-restore nft ufw firewall-cmd ebtables arptables`

| Action | Risk | Details |
|---|---|---|
| `-F` (flush), `nft flush ruleset`, `ufw reset`, `*-restore` | Critical | Rules that would be lost (as root), resulting policy per chain |
| `-P INPUT DROP`, `ufw default deny` | High/Critical | Everything not allowed is dropped |
| `-A/-I … -j DROP/REJECT` | High | Readable description: "tcp traffic, destination port 22 will be DROPPED" |
| `ufw enable` | High | Over SSH with no rule for your port → **critical** + tip `ufw allow 22/tcp` |
| `ufw disable` | High | Every service becomes exposed |
| `-L`, `-S`, `-C`, `ufw status`, `nft list`, `--dry-run`, `--test` | — | Does not ask |

**SSH lock-out detection**: if the session comes from `SSH_CONNECTION`, it warns that the change may
leave you **without access** and suggests a scheduled rollback (`shutdown -r +5`).

## network — Network
`ip ifconfig ifdown ifup nmcli netplan route dhclient hostname hostnamectl wg-quick resolvectl`

- `ip link set eth0 down`, `ifdown`, `nmcli con down`, `dhclient -r`: shows the affected IPs and
  whether it is **the interface of your SSH session** (via `ip route get <client-ip>`).
- `ip addr del/flush`, `ip route del default`: loss of the gateway.
- `netplan apply`: recommends `netplan try`.
- `hostname new`: services that depend on the name.
- Queries (`ip a`, `ip route show`, `nmcli dev status`) do not ask.

## packages — Packages
`apt apt-get aptitude dpkg snap flatpak pip pip3 do-release-upgrade`

For `apt`/`apt-get`/`aptitude` a **real simulation** with `apt-get -s` is run and shown:

```text
│  ◉ SIMULATION — what would happen
│      • 3 packages REMOVED: openssh-server, ssh-import-id, ubuntu-server
│  ▲ WARNINGS
│      ✖ Besides what you asked for, 2 other packages that depend on it will be removed.
│      ✖ ESSENTIAL packages would be removed (openssh-server). The system may…
```

- Risk depends on what happens: install (low), upgrade (medium, high if it touches
  kernel/libc/systemd/ssh), remove (high), essential packages (critical).
- If the simulation says nothing changes, it does not ask.
- `apt update`, `apt list`, `apt show`, `-s/--simulate` do not ask.
- `dpkg -r/-P`, `--force-*`, local `.deb` files, `pip` outside a venv (PEP 668), `snap remove`,
  `flatpak uninstall --delete-data`, `do-release-upgrade`.

## services — Services
`systemctl service update-rc.d journalctl`

- `stop`, `restart`, `kill`, `disable`, `mask`, `isolate`… show the **current state**, whether it
  starts at boot, PID, since when, and **the units that require it** (which would also stop).
- Services in `critical_services` → high risk.
- `ssh`/`sshd`, network and firewall → lock-out warning. For `restart ssh` it reminds you of `sshd -t`.
- `systemctl reboot/poweroff/rescue…` → power analyzer.
- `journalctl --vacuum-*` → space and logs that are lost.
- `status`, `list-units`, `is-active`, `cat`, `show`… do not ask.

## power — Power
`reboot shutdown poweroff halt init telinit` (+ `systemctl reboot`…)

Shows uptime, open sessions (`who`), number of processes and **important running processes**
(databases, Docker, VMs, Samba/NFS, backups). A **package installation in progress**
(`dpkg`/`apt`/`unattended-upgrades`) → critical. Powering off over SSH: warns that nobody will be able
to power it on without physical/IPMI access. `shutdown -c` and `-k` do not ask.

## disk — Disks and filesystems
`mkfs mkfs.* mke2fs mkswap fdisk sfdisk cfdisk gdisk sgdisk parted wipefs dd mount umount swapoff lvremove vgremove pvremove lvreduce lvresize mdadm zpool zfs cryptsetup blkdiscard resize2fs`

Per device: size, model, current content (`blkid`: type, label, UUID — as root), **whether it is
mounted and where** (including partitions of a whole disk), whether it is **active swap**. `dd`
distinguishes device / file, `if=/dev/zero`. `umount` shows processes using the mount point and warns
about `-l/-f`. `swapoff` compares used swap with free RAM. ZFS/LVM/mdadm/LUKS with their critical
cases (`destroy`, `rollback`, `--zero-superblock`, `luksFormat`, `erase`…).

## permissions — Permissions
`chmod chown chgrp setfacl chattr`

`chmod` computes the **resulting mode** (octal and symbolic, `u+x`, `go-r`, `a=rX`…):

```text
│      • /etc drwxr-xr-x (755) → drwxrwxrwx (777)
│         └ ANY user of the system will be able to modify it
│         └ 1,911 files and folders inside will also change
```

Warns about setuid, removing the owner's permissions, numeric modes with `-R`, protected paths;
`chown` checks that the user/group exist; `chattr +i` explains immutability.

## users — Users and groups
`userdel deluser usermod passwd groupdel delgroup gpasswd chpasswd chage`

`userdel -r`: size of the home that is deleted, active processes, whether it is an administrator,
system accounts (UID < 1000), **your own account**. `usermod -G` **without `-a`**: lists the groups
that will be lost (`sudo`!). `passwd -d/-l`, `deluser user sudo`, `gpasswd -M`…

## processes — Processes
`kill killall pkill`

Resolves **which processes** would receive the signal (PID, user, command line) and explains the
signal (`-9` = no cleanup). PID 1 and vital processes (`sshd`, `systemd-*`, `dockerd`, databases…) →
high/critical. `kill -1` → critical. `kill -0`, `-l` and jobs (`%1`) do not ask.

## overwrite — Overwrite / move
`mv cp truncate ln rsync`

Only asks if **something existing is going to be replaced** (or if a system path is moved): shows
which file is replaced and its current content. `-n`/`--update=none` do not ask; `-b` (backup) lowers
the risk. `rsync --delete*` without `--dry-run`, `truncate -s 0`, `ln -sf` over a file.

## config — Configuration files
`nano vi vim nvim emacs sed tee` (and `sudoedit` / `sudo -e`)

Only for paths inside `critical_config_paths` (`/etc`, `/boot`…). Specific tips: `visudo` for
sudoers, `sshd -t`, `findmnt --verify` for fstab, `netplan try`, `vipw`. `sed -i` **previews** how
many lines would change and shows `-`/`+` examples. `tee` without `-a` overwrites.

## cron — Scheduled jobs
`crontab`

`crontab -r` (right next to `-e`!): counts the jobs that would be lost. `crontab file`: replaces the
current table.

## containers — Containers and VMs
`docker podman kubectl helm virsh lxc qm pct`

`docker system prune -a --volumes`, `volume rm`, `compose down -v`, `kubectl delete namespace`,
`helm uninstall`, `virsh destroy/undefine`, `qm/pct destroy` (Proxmox)…

## system — System / kernel
`sysctl rmmod modprobe update-grub grub-install grub-mkconfig update-initramfs timedatectl date hwclock`

`sysctl -w` shows **current value → new**; `rmmod` shows what uses the module; GRUB and initramfs warn
that the machine might not boot; time changes break TLS/Kerberos/2FA.

## Custom commands

Any command added to a category without a specific analyzer (or through `[[custom]]`) gets a
**generic warning** with the full command and its real path. See [Configuration](Configuration.md).
