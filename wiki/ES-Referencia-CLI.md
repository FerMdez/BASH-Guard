# Referencia de comandos

> 🌐 **Idioma:** Español · [English](CLI-Reference.md)

```text
bash-guard <comando> [opciones]
bashguard <comando> [opciones]     # alias, mismo comportamiento
```

> [!NOTE]  
> `bashguard` (sin guion) es un alias de `bash-guard`: todos los comandos de esta página funcionan
> con cualquiera de los dos nombres.

## Ayuda e información

| Comando | Descripción |
|---|---|
| `bash-guard`, `bash-guard help`, `-h`, `--help` | Ayuda general |
| `bash-guard help trash` / `config` / `rules` | Ayuda de un tema |
| `bash-guard version`, `-V`, `--version` | Versión |
| `bash-guard status` | Estado: protección (sistema y shell actual), gancho, configuración, papelera, purga programada |
| `man bash-guard` | Página de manual |

## Análisis

| Comando | Descripción |
|---|---|
| `bash-guard explain "<línea de comando>"` | Muestra el aviso **sin ejecutar nada**. Admite `sudo …` y comodines |

## Reglas

| Comando | Descripción |
|---|---|
| `bash-guard rules [list]` | Categorías, comandos vigilados y reglas personalizadas |
| `sudo bash-guard rules add <categoría> <cmd>...` | Vigilar comandos (crea la categoría si no existe) |
| `sudo bash-guard rules remove <cmd>...` | Dejar de vigilar comandos |
| `sudo bash-guard rules enable <categoría>` | Activar una categoría |
| `sudo bash-guard rules disable <categoría>` | Desactivar una categoría |

## Papelera

| Comando | Descripción |
|---|---|
| `bash-guard trash [list] [--all]` | Listar (root + `--all`: todos los usuarios) |
| `bash-guard trash restore <ref>... [--to <ruta>]` | Restaurar |
| `bash-guard trash info <ref>` | Detalles |
| `bash-guard trash delete <ref>... [-y]` | Borrar definitivamente |
| `bash-guard trash empty [--all] [-y]` | Vaciar |
| `bash-guard trash put <ruta>...` | Enviar a la papelera manualmente |
| `bash-guard trash purge [--days N] [--quiet]` | Purgar caducados (lo que hace la tarea diaria) |
| `sudo bash-guard trash setup` | Crear el directorio con permisos `1777` |
| `bash-guard trash path` | Ruta de tu carpeta privada |

`<ref>` = número de la lista · ID · prefijo único del ID · ruta original · nombre del fichero.

## Configuración

| Comando | Descripción |
|---|---|
| `bash-guard config [show]` | Mostrar el fichero |
| `bash-guard config path` | Ruta del fichero |
| `sudo bash-guard config edit` | Editar con validación y guardado atómico |
| `bash-guard config get <clave>` | Leer (ej. `trash.retention_days`) |
| `sudo bash-guard config set <clave> <valor>` | Cambiar (conserva comentarios). Listas: `a,b,c` o `["a","b"]` |
| `bash-guard config validate` | Validar |
| `sudo bash-guard config reset` | Valores por defecto (con copia `.bak`) |
| `bash-guard lang` | Ver idioma |
| `sudo bash-guard lang en\|es` | Cambiar idioma |
| `sudo bash-guard enable` | Activar la protección en todo el sistema |
| `sudo bash-guard disable [-y]` | Desactivarla (pregunta) |
| `bash-guard reload` | Recargar la lista de comandos en la shell actual |

## Uso interno

| Comando | Descripción |
|---|---|
| `bash-guard check [--sudo] -- <cmd> <args>...` | Lo usa el gancho. Códigos: `0` ejecutar · `1` cancelado · `2` gestionado (papelera) · `3` fallo de papelera |
| `bash-guard init bash` | Genera el código Bash del gancho |
| `bash-guard __complete <qué>` | Datos para el autocompletado |
| `bash-guard __install` | Lo usa `postinst` (configuración inicial + papelera) |

## Variables de entorno

| Variable | Efecto |
|---|---|
| `BASH_GUARD=off` | Saltar la comprobación (si `allow_bypass = true`) |
| `BASH_GUARD_NO_HOOK=1` | No cargar el gancho (debe definirse antes de `/etc/bash.bashrc`) |
| `BASH_GUARD_CONFIG=/ruta` | Fichero de configuración alternativo (pruebas) |
| `NO_COLOR=1` | Sin colores |
| `VISUAL`, `EDITOR` | Editor de `config edit` |
