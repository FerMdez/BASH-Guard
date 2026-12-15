# Seguridad y limitaciones

> 🌐 **Idioma:** Español · [English](Security.md)

## Qué ES bash-guard

Una **red de seguridad contra errores humanos** en sesiones interactivas: el `rm -rf` en el
directorio equivocado, el `iptables -F` por SSH, el `apt autoremove` que se lleva medio sistema, el
`crontab -r` en vez de `-e`, el `mkfs` en `/dev/sdb` en vez de `/dev/sdc`…

## Qué NO es

**No es una barrera de seguridad** frente a usuarios o programas malintencionados:

- Cualquiera puede usar `command rm`, `/usr/bin/rm`, otra shell (`sh`, `zsh`), un script, Python…
- Solo intercepta lo que se teclea en **Bash interactiva**.
- `xargs rm`, `find -exec rm` dentro de otros programas, `make`, etc. llaman a los binarios
  directamente.

Para control de acceso real usa permisos, `sudoers` restrictivos, AppArmor/SELinux, copias de
seguridad e instantáneas (ZFS/Btrfs/LVM).

## Decisiones de diseño seguras

| Situación | Comportamiento |
|---|---|
| No hay terminal para preguntar | **Cancela** (exit 1) |
| Respuesta vacía, EOF, Ctrl+C/D, tiempo agotado | **Cancela** |
| Error interno de un analizador | Muestra un **aviso genérico** y pregunta igualmente |
| Configuración con errores | Usa los **valores por defecto** (no se desactiva) |
| Binario ausente (desinstalación a medias) | Avisa y ejecuta el comando (para no romper la shell) |
| Simulaciones | Solo operaciones de lectura o *dry-run*, con timeout |
| `BASH_GUARD=off` | Solo si `allow_bypass = true`, y queda registrado |

## Papelera

- Carpeta privada `0700` por usuario dentro de una base `1777` con *sticky bit*.
- Se rechazan carpetas que sean enlaces simbólicos o de otro propietario.
- Los IDs se validan estrictamente; la purga de root nunca sigue rutas escritas por los usuarios.
- **Los datos en la papelera siguen existiendo**: si borras información sensible para que deje de
  existir, usa `s` (borrar) o `shred`, no la papelera. Ten en cuenta también el RGPD/LOPDGDD y tus
  políticas de retención.

## Privacidad

Solo se registran en syslog las decisiones sobre comandos **críticos** (no todo lo que se teclea).
Puedes desactivarlo con `audit.syslog = false`.

## Integridad de lo que instalas

- Los commits y etiquetas de cada versión están firmados (*Verified* en GitHub).
- El repositorio APT (`Release`/`InRelease`) y el `SHA256SUMS` de cada release están firmados con la
  clave del repositorio; ver [Instalación](ES-Instalacion.md) para verificarlos y
  [Versiones y repositorio APT](ES-Publicacion.md#claves-de-firma-y-su-rotación) para la política de
  claves.

## Informar de vulnerabilidades

Abre un *Security Advisory* privado en GitHub (pestaña *Security*) en lugar de un *issue* público.
Ver la [política de seguridad](https://github.com/FerMdez/BASH-Guard/blob/master/SECURITY.md).
