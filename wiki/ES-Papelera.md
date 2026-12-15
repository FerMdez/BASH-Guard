# Papelera de reciclaje

> 🌐 **Idioma:** Español · [English](Recycle-Bin.md)

Cuando un comando va a **borrar ficheros o directorios** (`rm`, `rmdir`, `unlink`), la tarjeta ofrece
una tercera opción además de `s/N`:

```text
│      [p] Papelera — en vez de borrar, MOVER los elementos a la papelera de
│          bash-guard (/var/lib/bash-guard/trash). Podrás recuperarlos con
│          `bash-guard trash restore` durante 30 días; después se eliminan
│          automáticamente.
╰─▶ ¿Continuar? [s/N/p]: p
  ♻ Moviendo a la papelera en lugar de borrar…

  ♻ /srv/web/proyecto  → 20261214-142538-92cc  (2,3 GiB)
  ♻ /srv/web/notas.txt → 20261214-142538-39e7  (9 B)

  ℹ 2 elemento(s) en la papelera durante 30 días. Para recuperar: bash-guard trash list
```

El comando original (`rm`) **no se ejecuta**: los elementos se **mueven** intactos (con permisos,
propietario y fechas).

## Estructura

```text
/var/lib/bash-guard/trash/            root:root  1777   (como /tmp)
├── 1000/                             fer        0700   (carpeta privada de cada usuario, por UID)
│   ├── files/20261214-142538-92cc/   el directorio movido, tal cual
│   └── info/20261214-142538-92cc.json
└── 0/                                root       0700   (lo borrado con sudo)
```

Cada `info/*.json` guarda: ruta original, fecha de borrado, tamaño, tipo, usuario, UID y el comando
que lo originó.

- Nadie puede ver ni tocar la papelera de otro usuario (salvo root).
- Mover dentro del mismo sistema de ficheros es instantáneo (`rename`). Si el fichero está en otro
  disco, se **copia** y después se borra el original; si la copia falla, **el original no se toca**.
- No se ofrece la papelera para: la propia papelera, puntos de montaje, `/`, o elementos mayores que
  `trash.max_item_size_mb` (si lo configuras).

## Gestión

```bash
bash-guard trash list                 # tus elementos (el 1 es el más reciente)
sudo bash-guard trash list --all      # los de todos los usuarios (root)
bash-guard trash info 1               # detalles
bash-guard trash restore 1            # restaurar el más reciente en su ruta original
bash-guard trash restore 20261214-142538-92cc --to ~/recuperado/
bash-guard trash restore notas.txt    # también por nombre o ruta original
bash-guard trash delete 2             # borrar definitivamente (pregunta)
bash-guard trash empty                # vaciar tu papelera (pregunta; -y para no preguntar)
bash-guard trash put viejo.log        # mandar algo a la papelera a mano
```

`<ref>` puede ser: número de la lista, ID completo, prefijo único del ID, ruta original o nombre del
fichero.

Si al restaurar ya existe algo en la ruta original, bash-guard **no lo sobrescribe**: usa `--to`.

```text
  #  ID                    BORRADO           CADUCA      TAMAÑO  RUTA ORIGINAL
  ──────────────────────────────────────────────────────────────────────────────
  1  20261214-142538-39e7  2026-12-14 14:25  en 29 días  9 B     /srv/web/notas.txt
  2  20261214-142538-92cc  2026-12-14 14:25  en 29 días  2,3 GiB /srv/web/proyecto/
```

## Purga automática

Una tarea programada diaria borra definitivamente los elementos con más de
**`trash.retention_days`** días (30 por defecto):

| Sistema | Mecanismo |
|---|---|
| Con systemd | `bash-guard-purge.timer` → `bash-guard-purge.service` → `bash-guard trash purge --quiet` |
| Sin systemd | `/etc/cron.daily/bash-guard` |

```bash
systemctl list-timers bash-guard-purge.timer    # próxima ejecución
sudo bash-guard trash purge                      # purgar ahora (lo mismo que la tarea)
sudo bash-guard trash purge --days 7             # purgar ahora lo de más de 7 días
journalctl -t bash-guard | grep purge            # historial
```

Cambiar la retención (efecto inmediato, también en la siguiente purga):

```bash
sudo bash-guard config set trash.retention_days 15
```

## Cambiar la ubicación

Si `/var` es pequeño, apunta la papelera a otro disco:

```bash
sudo bash-guard config set trash.dir /srv/bash-guard-trash
sudo bash-guard trash setup         # la crea con los permisos correctos
```

> Consejo: ponla en el **mismo sistema de ficheros** que los datos que sueles borrar para que el
> movimiento sea instantáneo y no ocupe espacio extra.

Si usas otra ruta con systemd, añade también un *drop-in* para la purga
(`sudo systemctl edit bash-guard-purge.service`):

```ini
[Service]
ReadWritePaths=/srv/bash-guard-trash
[Unit]
ConditionPathIsDirectory=
```

## Espacio en disco

Lo que está en la papelera **sigue ocupando espacio**. Vigílalo con `bash-guard status` y, si hace
falta, `bash-guard trash empty` o una retención menor.
