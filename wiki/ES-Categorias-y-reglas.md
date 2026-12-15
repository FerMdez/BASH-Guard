# Categorías y reglas

> 🌐 **Idioma:** Español · [English](Categories-and-Rules.md)

bash-guard no se limita a una lista de nombres: cada categoría tiene un **analizador** que entiende
las opciones del comando y decide si **esa invocación concreta** es crítica. Así `systemctl status`
nunca pregunta, pero `systemctl stop ssh` sí (y te avisa si estás conectado por SSH).

Consulta la lista activa en tu sistema con `bash-guard rules`.

## delete — Eliminación
`rm rmdir unlink shred wipe srm find`

| Pregunta cuando… | Simulación |
|---|---|
| Algún objetivo **existe** | Por cada elemento: tipo, tamaño, líneas, fecha, propietario. Directorios con `-r`: nº de ficheros/carpetas, tamaño total, los 3 más grandes, repositorios Git dentro, **sistemas de ficheros montados dentro** |
| `find … -delete` / `-exec rm` | Ejecuta el mismo `find` cambiando la acción por `-print` y muestra **las coincidencias reales** |

Advertencias: rutas protegidas, `/` y `--no-preserve-root`, puntos de montaje, tu directorio actual
dentro, enlaces duros, permisos insuficientes, la propia papelera. **Ofrece la papelera** (`rm`,
`rmdir`, `unlink`). `shred`/`wipe` avisan de que es irreversible incluso para herramientas forenses.

No pregunta: objetivos inexistentes, `--help`, rutas en `ignore_paths`, `rm dir` sin `-r` (no borraría nada).

## firewall — Cortafuegos
`iptables ip6tables iptables-nft iptables-legacy iptables-restore nft ufw firewall-cmd ebtables arptables`

| Acción | Riesgo | Detalles |
|---|---|---|
| `-F` (flush), `nft flush ruleset`, `ufw reset`, `*-restore` | Crítico | Reglas que se perderían (como root), política resultante por cadena |
| `-P INPUT DROP`, `ufw default deny` | Alto/Crítico | Todo lo no permitido se descarta |
| `-A/-I … -j DROP/REJECT` | Alto | Descripción legible: «el tráfico protocolo tcp, puerto destino 22 será DESCARTADO» |
| `ufw enable` | Alto | Si estás por SSH y no hay regla para tu puerto → **crítico** + consejo `ufw allow 22/tcp` |
| `ufw disable` | Alto | Todos los servicios quedan expuestos |
| `-L`, `-S`, `-C`, `ufw status`, `nft list`, `--dry-run`, `--test` | — | No pregunta |

**Detección de bloqueo SSH**: si la sesión viene de `SSH_CONNECTION`, se avisa de que el cambio puede
dejarte **sin acceso** y se sugiere una vuelta atrás programada (`shutdown -r +5`).

## network — Red
`ip ifconfig ifdown ifup nmcli netplan route dhclient hostname hostnamectl wg-quick resolvectl`

- `ip link set eth0 down`, `ifdown`, `nmcli con down`, `dhclient -r`: muestra las IP afectadas y si
  es **la interfaz de tu sesión SSH** (vía `ip route get <ip-cliente>`).
- `ip addr del/flush`, `ip route del default`: pérdida de la puerta de enlace.
- `netplan apply`: recomienda `netplan try`.
- `hostname nuevo`: servicios que dependen del nombre.
- Consultas (`ip a`, `ip route show`, `nmcli dev status`) no preguntan.

## packages — Paquetes
`apt apt-get aptitude dpkg snap flatpak pip pip3 do-release-upgrade`

Para `apt`/`apt-get`/`aptitude` se ejecuta una **simulación real** con `apt-get -s` y se muestra:

```text
│  ◉ SIMULACIÓN — qué pasaría
│      • 3 paquetes ELIMINADOS: openssh-server, ssh-import-id, ubuntu-server
│  ▲ ADVERTENCIAS
│      ✖ Además de lo que has pedido, se eliminarán otros 2 paquetes que dependen de ello.
│      ✖ Se eliminarían paquetes ESENCIALES (openssh-server). El sistema puede…
```

- Riesgo según lo que pase: instalar (bajo), actualizar (medio, alto si toca kernel/libc/systemd/ssh),
  eliminar (alto), esenciales (crítico).
- Si la simulación dice que no cambia nada, no pregunta.
- `apt update`, `apt list`, `apt show`, `-s/--simulate` no preguntan.
- `dpkg -r/-P`, `--force-*`, `.deb` locales, `pip` fuera de un venv (PEP 668), `snap remove`,
  `flatpak uninstall --delete-data`, `do-release-upgrade`.

## services — Servicios
`systemctl service update-rc.d journalctl`

- `stop`, `restart`, `kill`, `disable`, `mask`, `isolate`… muestra **estado actual**, si arranca al
  inicio, PID, desde cuándo, y **las unidades que lo requieren** (que también se pararían).
- Servicios de `critical_services` → riesgo alto.
- `ssh`/`sshd`, red y cortafuegos → aviso de bloqueo. Para `restart ssh` recuerda `sshd -t`.
- `systemctl reboot/poweroff/rescue…` → analizador de energía.
- `journalctl --vacuum-*` → espacio y registros que se pierden.
- `status`, `list-units`, `is-active`, `cat`, `show`… no preguntan.

## power — Energía
`reboot shutdown poweroff halt init telinit` (+ `systemctl reboot`…)

Muestra tiempo encendido, sesiones abiertas (`who`), nº de procesos y **procesos importantes en
ejecución** (bases de datos, Docker, VMs, Samba/NFS, copias de seguridad). Si hay una **instalación
de paquetes en curso** (`dpkg`/`apt`/`unattended-upgrades`) → crítico. Apagar por SSH: aviso de que
nadie podrá encenderlo sin acceso físico/IPMI. `shutdown -c` y `-k` no preguntan.

## disk — Discos y sistemas de ficheros
`mkfs mkfs.* mke2fs mkswap fdisk sfdisk cfdisk gdisk sgdisk parted wipefs dd mount umount swapoff lvremove vgremove pvremove lvreduce lvresize mdadm zpool zfs cryptsetup blkdiscard resize2fs`

Por dispositivo: tamaño, modelo, contenido actual (`blkid`: tipo, etiqueta, UUID — como root), **si
está montado y dónde** (incluyendo particiones de un disco completo), si es **swap activa**. `dd`
distingue dispositivo / fichero, `if=/dev/zero`. `umount` muestra procesos que usan el punto de
montaje y avisa de `-l/-f`. `swapoff` compara swap usada con RAM libre. ZFS/LVM/mdadm/LUKS con
sus casos críticos (`destroy`, `rollback`, `--zero-superblock`, `luksFormat`, `erase`…).

## permissions — Permisos
`chmod chown chgrp setfacl chattr`

`chmod` calcula el **modo resultante** (octal y simbólico, `u+x`, `go-r`, `a=rX`…):

```text
│      • /etc drwxr-xr-x (755) → drwxrwxrwx (777)
│         └ CUALQUIER usuario del sistema podrá modificarlo
│         └ 1.911 ficheros y carpetas de dentro también cambiarán
```

Avisa de setuid, de quitar permisos al propietario, de modos numéricos con `-R`, de rutas
protegidas; `chown` comprueba que usuario/grupo existan; `chattr +i` explica la inmutabilidad.

## users — Usuarios y grupos
`userdel deluser usermod passwd groupdel delgroup gpasswd chpasswd chage`

`userdel -r`: tamaño del home que se borra, procesos activos, si es administrador, cuentas del
sistema (UID < 1000), **tu propia cuenta**. `usermod -G` **sin `-a`**: lista los grupos que se
perderán (¡`sudo`!). `passwd -d/-l`, `deluser user sudo`, `gpasswd -M`…

## processes — Procesos
`kill killall pkill`

Resuelve **qué procesos** recibirían la señal (PID, usuario, línea de comandos) y explica la señal
(`-9` = sin limpieza). PID 1 y procesos vitales (`sshd`, `systemd-*`, `dockerd`, bases de datos…) →
alto/crítico. `kill -1` → crítico. `kill -0`, `-l` y jobs (`%1`) no preguntan.

## overwrite — Sobrescritura / movimiento
`mv cp truncate ln rsync`

Solo pregunta si **algo existente se va a sustituir** (o si se mueve una ruta del sistema): muestra
qué fichero se sustituye y su contenido actual. `-n`/`--update=none` no preguntan; `-b` (copia de
seguridad) baja el riesgo. `rsync --delete*` sin `--dry-run`, `truncate -s 0`, `ln -sf` sobre un
fichero.

## config — Ficheros de configuración
`nano vi vim nvim emacs sed tee` (y `sudoedit` / `sudo -e`)

Solo para rutas dentro de `critical_config_paths` (`/etc`, `/boot`…). Consejos específicos:
`visudo` para sudoers, `sshd -t`, `findmnt --verify` para fstab, `netplan try`, `vipw`. `sed -i`
**previsualiza** cuántas líneas cambiarían y muestra ejemplos `-`/`+`. `tee` sin `-a` sobrescribe.

## cron — Tareas programadas
`crontab`

`crontab -r` (¡al lado de `-e`!): cuenta las tareas que se perderían. `crontab fichero`: sustituye
la tabla actual.

## containers — Contenedores y VMs
`docker podman kubectl helm virsh lxc qm pct`

`docker system prune -a --volumes`, `volume rm`, `compose down -v`, `kubectl delete namespace`,
`helm uninstall`, `virsh destroy/undefine`, `qm/pct destroy` (Proxmox)…

## system — Sistema / kernel
`sysctl rmmod modprobe update-grub grub-install grub-mkconfig update-initramfs timedatectl date hwclock`

`sysctl -w` muestra **valor actual → nuevo**; `rmmod` muestra qué usa el módulo; GRUB e initramfs
avisan de que el equipo podría no arrancar; cambios de hora rompen TLS/Kerberos/2FA.

## Comandos personalizados

Cualquier comando añadido a una categoría sin analizador específico (o mediante `[[custom]]`) recibe
un **aviso genérico** con el comando completo y su ruta real. Ver [Configuración](ES-Configuracion.md).
