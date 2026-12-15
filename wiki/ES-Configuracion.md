# Configuración

> 🌐 **Idioma:** Español · [English](Configuration.md)

Todo se configura en un único **fichero maestro**:

```text
/etc/bash-guard/config.toml
```

Es TOML, está comentado y lo genera la instalación. Los cambios tienen **efecto inmediato** en los
siguientes comandos (no hay demonio que reiniciar).

## Formas de editarlo

| Comando | Para qué |
|---|---|
| `sudo bash-guard config edit` | Abre `$VISUAL` / `$EDITOR` (o `nano`/`vi`) sobre una copia; **valida** al guardar y solo entonces la instala de forma atómica. Si hay errores, te deja corregirlos o descartar |
| `sudo bash-guard config set <clave> <valor>` | Cambia un valor **conservando los comentarios** y el formato |
| `bash-guard config get <clave>` | Lee un valor |
| `bash-guard config show` | Muestra el fichero |
| `bash-guard config validate` | Comprueba errores |
| `sudo bash-guard config reset` | Vuelve a los valores por defecto (guarda copia `.bak`) |
| `sudo nano /etc/bash-guard/config.toml` | También vale; luego ejecuta `bash-guard config validate` |

Si el fichero tiene un error, bash-guard **no se desactiva**: avisa y usa los valores por defecto.

Las claves que falten en tu fichero toman el valor por defecto (útil tras actualizar a una versión
con opciones nuevas).

## `[general]`

| Clave | Por defecto | Valores | Descripción |
|---|---|---|---|
| `enabled` | `true` | bool | Interruptor general. También `sudo bash-guard enable` / `disable` |
| `language` | `"en"` (`"es"` si el sistema está en español) | `"en"`, `"es"` | Idioma de todos los mensajes |
| `color` | `"auto"` | `auto`, `always`, `never` | `auto` respeta `NO_COLOR` y `TERM=dumb` |
| `unicode` | `true` | bool | Símbolos y cajas Unicode; `false` usa ASCII (consolas antiguas, serie) |
| `min_risk` | `"low"` | `low`, `medium`, `high`, `critical` | Nivel mínimo que pide confirmación |
| `prompt_timeout` | `0` | segundos | Cancela si no hay respuesta en ese tiempo (`0` = esperar siempre) |
| `allow_bypass` | `true` | bool | Permite `BASH_GUARD=off comando`. Ponlo a `false` en servidores compartidos |
| `ssh_lockout_check` | `true` | bool | Detecta cambios que pueden cortar tu sesión SSH |

## `[trash]`

| Clave | Por defecto | Descripción |
|---|---|---|
| `enabled` | `true` | Ofrecer la opción «papelera» en los borrados |
| `dir` | `"/var/lib/bash-guard/trash"` | Ubicación (ver [Papelera](ES-Papelera.md)) |
| `retention_days` | `30` | Días antes de la purga definitiva |
| `max_item_size_mb` | `0` | No ofrecer papelera para elementos mayores (MiB). `0` = sin límite |

## `[audit]`

| Clave | Por defecto | Descripción |
|---|---|---|
| `syslog` | `true` | Registrar cada decisión en syslog (`journalctl -t bash-guard`) |

## `[rules]`

| Clave | Descripción |
|---|---|
| `protected_paths` | Rutas **exactas** cuyo borrado, movimiento o cambio de permisos es **crítico** (`/`, `/etc`, `/usr`, `/home`…). Los directorios personales `/home/<usuario>` también se consideran protegidos |
| `critical_config_paths` | Directorios cuyo contenido es configuración crítica (`/etc`, `/boot`…): editar, sobrescribir, `sed -i`, `tee`… |
| `ignore_paths` | Patrones glob: si **todos** los objetivos de un borrado coinciden, no se pregunta. Ej.: `["/tmp/*", "/home/*/scratch/*"]` |
| `essential_packages` | Paquetes cuya desinstalación es **crítica** |
| `critical_services` | Servicios cuya parada/reinicio/deshabilitación es **crítica** |

## `[categories.<nombre>]`

Cada categoría agrupa comandos que comparten analizador:

```toml
[categories.delete]
enabled = true
commands = ["rm", "rmdir", "unlink", "shred", "wipe", "srm", "find"]
```

- `enabled = false` desactiva la categoría entera.
- Quitar un nombre de `commands` deja de vigilarlo.
- Añadir un nombre lo vigila; si el analizador de la categoría no lo conoce, se muestra un **aviso
  genérico** (con el comando completo) y se pide confirmación.
- Se admiten comodines: `"mkfs.*"`.
- Puedes crear categorías nuevas: `[categories.mis_herramientas]`.

Más cómodo desde la línea de comandos:

```bash
sudo bash-guard rules add packages composer npm
sudo bash-guard rules remove find
sudo bash-guard rules disable containers
bash-guard rules
```

Ver la lista completa en [Categorías y reglas](ES-Categorias-y-reglas.md).

## `[[custom]]` — reglas personalizadas

Para acciones críticas propias, con tu mensaje y tu nivel de riesgo:

```toml
[[custom]]
command = "git"
subcommands = ["push --force", "reset --hard", "clean"]
risk = "high"
message_en = "Rewrites or discards Git history / uncommitted work."
message_es = "Reescribe o descarta historial de Git / trabajo sin confirmar."

[[custom]]
command = "mysql"
subcommands = []            # cualquier uso
risk = "medium"
message_es = "Consola de la base de datos de PRODUCCIÓN."

[[custom]]
command = "zfs"
subcommands = ["destroy"]
risk = "critical"
message_es = "Recuerda: las instantáneas de este NAS no tienen copia externa."
```

Reglas de coincidencia de `subcommands`: la primera palabra debe ser el primer argumento que no es
opción, y el resto de palabras deben aparecer en cualquier posición. `"push --force"` coincide con
`git push origin main --force`.

Si el comando ya tiene un analizador, la regla **eleva** el riesgo y **añade** tu mensaje como
advertencia.

## Ejemplos de perfiles

**Servidor compartido estricto**
```toml
[general]
allow_bypass = false
min_risk = "low"
prompt_timeout = 120
```

**Solo lo grave (administradores expertos)**
```toml
[general]
min_risk = "high"
```

**NAS con mucho espacio en otro disco**
```toml
[trash]
dir = "/mnt/datos/.bash-guard-trash"
retention_days = 60
```
