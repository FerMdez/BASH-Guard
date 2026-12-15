# Uso

> 🌐 **Idioma:** Español · [English](Usage.md)

## El flujo básico

1. Escribes un comando y pulsas **ENTER**.
2. Si el comando **no está vigilado** (`ls`, `cat`, `git`…) se ejecuta normalmente: bash-guard ni
   siquiera se ejecuta.
3. Si **está vigilado**, bash-guard lo analiza (en milisegundos):
   - si esa invocación concreta **no es crítica** (`systemctl status`, `apt update`, `rm` de un
     fichero que no existe, `iptables -L`…), se ejecuta sin preguntar;
   - si **es crítica**, aparece la tarjeta de aviso y se espera tu respuesta.
4. Respondes:

| Tecla (es) | Tecla (en) | Acción |
|---|---|---|
| `s` / `si` / `sí` | `y` / `yes` | **Ejecutar** el comando exactamente como se escribió |
| `n`, `no` o **ENTER** | `n`, `no` o **ENTER** | **Cancelar**: no se ejecuta nada. Es la opción **por defecto** |
| `p` / `papelera` | `t` / `trash` | (solo borrados) **Mover a la papelera** en vez de borrar |

Cualquier otra respuesta vuelve a preguntar. `Ctrl+C` o `Ctrl+D` también cancelan.

> Ambos juegos de teclas funcionan en ambos idiomas (`y` y `s` son «sí»; `t` y `p` son «papelera»).

### Código de salida

| Resultado | `$?` |
|---|---|
| Ejecutado | el del propio comando |
| Cancelado | `1` |
| Movido a la papelera | `0` |

Esto permite encadenar con seguridad: `rm datos.db && echo borrado` no imprimirá nada si cancelas.

## Niveles de riesgo

| Nivel | Medidor | Color | Ejemplos |
|---|---|---|---|
| Bajo | `■■□□□` | cian | `apt install`, `chmod 600 fichero`, `crontab -r` con la tabla vacía |
| Medio | `■■■□□` | amarillo | `rm fichero.txt`, `systemctl stop nginx`, `mv` que sobrescribe |
| Alto | `■■■■□` | naranja | `rm -r proyecto/`, `apt remove` con dependencias, `chmod -R` |
| Crítico | `■■■■■` | rojo | `rm -rf /`, `iptables -F` por SSH, `mkfs`, `apt purge openssh-server`, `reboot` |

Con `general.min_risk` decides a partir de qué nivel se pregunta (ver [Configuración](ES-Configuracion.md)).

## Probar sin ejecutar: `explain`

```bash
bash-guard explain "rm -rf /var/www/html"
bash-guard explain "sudo apt purge openssh-server"
bash-guard explain "iptables -P INPUT DROP"
```

Muestra la misma tarjeta pero **sin ejecutar nada** y sin preguntar. Útil para aprender, documentar
procedimientos o comprobar una regla nueva. Los comodines (`*.log`) se expanden como haría Bash.

## Con `sudo`

Los comandos lanzados con `sudo` también se analizan (`sudo rm -rf /srv/data`, `sudo -u postgres
dropdb …`): bash-guard entiende las opciones de `sudo` (`-u`, `-E`, `-i`, `--`, `VAR=valor`…) y
analiza el comando real. La tarjeta se muestra **antes** de que `sudo` pida la contraseña.

Si eliges **papelera** en un `sudo rm`, el movimiento se hace como root (`sudo bash-guard trash put`)
y el elemento va a la papelera de **root**: recupéralo con `sudo bash-guard trash restore …`.

## Saltarse la comprobación (a propósito)

| Forma | Efecto |
|---|---|
| `command rm fichero` | Builtin estándar de Bash: ejecuta el `rm` real, sin funciones. **Siempre disponible.** |
| `/usr/bin/rm fichero` | Ruta absoluta: tampoco pasa por bash-guard |
| `\rm fichero` | Evita alias, **no** funciones: *sí* pasa por bash-guard |
| `BASH_GUARD=off rm fichero` | Salta la comprobación una vez, **si** `general.allow_bypass = true`. Queda registrado en la auditoría |
| `export BASH_GUARD=off` | Desactiva bash-guard en esa sesión (misma condición) |

Los **scripts** (`bash script.sh`), **cron**, `ssh host comando`, Ansible, etc. **no se ven
afectados**: el gancho solo se carga en shells **interactivas**.

## Comandos encadenados, tuberías y subshells

Cada comando se analiza **en el momento en que se va a ejecutar**, con los argumentos ya expandidos
por Bash (comodines, variables, comillas):

```bash
rm *.log                     # analiza la lista real de ficheros
cd /tmp && rm -r cache       # se pregunta al llegar a rm
find . -name '*.tmp' | xargs rm   # xargs ejecuta /usr/bin/rm directamente: NO se intercepta
for f in *.bak; do rm "$f"; done  # pregunta por cada fichero
```

> Para lotes grandes es más cómodo `rm *.bak` (una sola pregunta) o `command rm …` si ya lo has
> revisado.

Si **no hay terminal** para preguntar (por ejemplo `echo | bash -i`), un comando crítico se
**cancela** (falla de forma segura) con un mensaje en `stderr`.

## Alias

Los alias siguen funcionando: `alias rm='rm -i'` se expande primero y después pasa por bash-guard
(que además te avisará de que `rm` también preguntará).

## Shells ya abiertas

- El gancho se carga al abrir la shell. Tras instalar, abre un terminal nuevo.
- Si cambias la lista de comandos vigilados, las shells abiertas la recargan automáticamente tras
  cualquier comando `bash-guard …`, o con `bash-guard reload`.
- Para cargarlo a mano en una shell: `source /usr/share/bash-guard/bash-guard.bash`.
