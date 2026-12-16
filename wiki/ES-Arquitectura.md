# Arquitectura

> 🌐 **Idioma:** Español · [English](Architecture.md)

## Visión general

```text
 Usuario teclea:  rm -r proyecto  ⏎
        │
        ▼
 ┌──────────────────────────── Bash interactiva ────────────────────────────┐
 │  /etc/bash.bashrc ──► /usr/share/bash-guard/bash-guard.bash              │
 │        eval "$(bash-guard init bash)"   (una vez por shell)              │
 │                                                                          │
 │  rm() { __bash_guard_exec 'rm' "$@"; }      ← función envoltorio         │
 │  sudo() { …check --sudo… ; command sudo "$@"; }                          │
 │                                                                          │
 │  __bash_guard_exec rm -r proyecto                                        │
 │     ├─► bash-guard check -- rm -r proyecto   (argumentos YA expandidos)  │
 │     │        exit 0 → command rm -r proyecto                             │
 │     │        exit 1 → cancelado (return 1)                               │
 │     │        exit 2 → movido a la papelera (return 0)                    │
 └─────┴────────────────────────────────────────────────────────────────────┘
                    │
                    ▼
 ┌───────────────────────── bash-guard check (Rust) ────────────────────────┐
 │ config::load()  →  /etc/bash-guard/config.toml (+ valores por defecto)   │
 │ i18n::set_lang  →  en / es                                               │
 │ analysis::analyze(ctx)                                                   │
 │    ├─ category_of("rm") = "delete"  → delete::analyze                    │
 │    ├─ Verdict::Safe   → exit 0 (sin preguntar)                           │
 │    └─ Verdict::Risky(Analysis{risk, action, effects, warnings, trash})   │
 │ + reglas [[custom]]  + filtro min_risk                                   │
 │ render::card()  → /dev/tty (colores, Unicode, ancho del terminal)        │
 │ leer respuesta de /dev/tty  (por defecto: No)                            │
 │ audit::log()    → syslog                                                 │
 │ trash::put()    → /var/lib/bash-guard/trash/<uid>/                       │
 └──────────────────────────────────────────────────────────────────────────┘
```

### ¿Por qué funciones envoltorio y no `trap DEBUG`?

Se evaluaron tres enfoques:

| Enfoque | Problemas |
|---|---|
| `bind -x` sobre ENTER (interceptar la línea) | Hay que *parsear* Bash (comillas, `$()`, `&&`, heredocs, comodines…); frágil |
| `trap … DEBUG` + `extdebug` | Se dispara para **todo** (prompt, funciones de otros, completado), complica `$?`, interfiere con otras herramientas (`bash-preexec`, starship…) y en subshells/tuberías no puede cancelar bien |
| **Funciones con el nombre del comando** ✅ | Bash ya ha resuelto comillas, variables, comodines y redirecciones: recibimos **exactamente** los argumentos que recibiría el programa. Funciona en `&&`, `;`, bucles, subshells y tuberías. Si se cancela, la función devuelve `1` |

Las funciones se definen **solo en shells interactivas**, así que scripts y cron no cambian. `command
<cmd>` (builtin) se salta las funciones, lo que da una vía de escape estándar.

El binario se invoca con `</dev/null` y lee/escribe directamente en **`/dev/tty`**, de modo que
funciona aunque el comando esté en una tubería (`cat x | rm …`) y no consume la entrada del comando.

## Módulos (Rust)

```text
src/
├── main.rs            arranque (SIGPIPE por defecto) → cli::run
├── cli.rs             subcomandos: help, status, explain, rules, trash, config, lang, enable…
├── guard.rs           `check`: flujo de intercepción, parseo de sudo, respuesta, papelera vía sudo
├── shell.rs           `init bash`: genera las funciones; estado del gancho
├── config.rs          modelo serde, validación, plantilla embebida, edición con toml_edit
├── i18n.rs            idioma activo, detección del locale, macros tr!/trf!
├── ui.rs              colores ANSI, símbolos Unicode/ASCII, anchos, ajuste de línea, tarjetas, tablas
├── render.rs          tarjeta de aviso, opciones, interpretación de respuestas
├── trash.rs           put / list / find / restore / delete / purge, copia entre sistemas de ficheros
├── audit.rs           syslog(3)
├── args.rs            parser de opciones estilo GNU y `shell_split` (para `explain`)
├── util.rs            tamaños, fechas, rutas, usuarios, montajes, procesos, SSH, sondas con timeout
└── analysis/
    ├── mod.rs         Risk, Analysis, Verdict, Ctx, despacho por categoría, reglas custom
    ├── delete.rs      rm, rmdir, unlink, shred, wipe, find -delete
    ├── firewall.rs    iptables*, nft, ufw, firewall-cmd
    ├── network.rs     ip, ifconfig, ifup/down, nmcli, netplan, route, hostname…
    ├── packages.rs    apt (simulación apt-get -s), dpkg, snap, flatpak, pip…
    ├── services.rs    systemctl, service, update-rc.d, journalctl
    ├── disk.rs        mkfs, particiones, dd, mount/umount, LVM, mdadm, ZFS, LUKS…
    ├── files.rs       chmod (cálculo del modo), chown, mv/cp/ln/rsync/truncate, editores, sed -i, tee
    └── misc.rs        energía, usuarios, procesos, cron, contenedores, sysctl/kernel, genérico
```

### Modelo de análisis

```rust
pub enum Verdict { Safe, Risky(Analysis), Unknown }

pub struct Analysis {
    pub category: String,
    pub risk: Risk,                 // Low | Medium | High | Critical
    pub action: String,             // «Eliminar permanentemente "x"»
    pub summary: Vec<String>,       // explicación de opciones
    pub effects: Vec<Effect>,       // simulación (sangría + tono: Bad/Warn/Good/Muted)
    pub warnings: Vec<String>,
    pub tips: Vec<String>,
    pub trash: Option<TrashPlan>,   // si se ofrece la papelera
}
```

Cada analizador recibe un `Ctx` (configuración, nombre, argumentos, si va por `sudo`, si se ejecuta
como root, información SSH perezosa) y devuelve un `Verdict`. `Unknown` produce el aviso genérico.

### Principios de diseño

- **Nunca ejecutar nada destructivo para simular.** Las sondas son de solo lectura (`apt-get -s`,
  `find … -print`, `sed` sin `-i`, `systemctl show`, `blkid`, `ip route get`), con **timeout** y en
  su propio grupo de procesos (se matan si tardan).
- **Fallar de forma segura.** Sin terminal → cancelar. Error en un analizador (`panic`) → aviso
  genérico, nunca «ejecutar sin preguntar». Configuración rota → valores por defecto + aviso.
- **Rápido.** Los comandos no vigilados no lanzan ningún proceso. Los recorridos de directorios están
  limitados (nº de entradas y milisegundos) y no cruzan a otros sistemas de ficheros.
- **Sin dependencias en tiempo de ejecución** salvo libc. Dependencias de compilación mínimas:
  `libc`, `serde`, `serde_json`, `toml`, `toml_edit`.

## Papelera: seguridad

- Base `1777` (sticky) y carpeta por UID `0700` creada por el propio usuario; se rechaza si es un
  enlace simbólico o pertenece a otro usuario.
- Los IDs (`AAAAMMDD-HHMMSS-xxxx`) se validan (`[A-Za-z0-9-]`) y deben coincidir con el nombre del
  fichero `info`: un usuario no puede hacer que la purga de root borre rutas arbitrarias.
- Escritura en tres pasos: metadatos temporales → mover datos → publicar metadatos.

## Gancho Bash generado (extracto)

```bash
__BASH_GUARD_BIN='/usr/bin/bash-guard'
__bash_guard_exec() {
  local __bg_name=$1 __bg_rc; shift
  "$__BASH_GUARD_BIN" check -- "$__bg_name" "$@" </dev/null
  __bash_guard_after $? "$__bg_name"; __bg_rc=$?
  case $__bg_rc in
    0) command "$__bg_name" "$@" ;;
    2) return 0 ;;
    *) return $__bg_rc ;;
  esac
}
rm() { __bash_guard_exec 'rm' "$@"; }
mkfs.ext4() { __bash_guard_exec 'mkfs.ext4' "$@"; }
…
```

Los comodines de la configuración (`mkfs.*`) se expanden contra los ejecutables del `PATH` al generar
el gancho.

## Integración manual (`.tar.gz` portable)

En sistemas sin el paquete Debian:

```bash
sudo install -m 0755 bash-guard /usr/local/bin/bash-guard
sudo bash-guard __install                      # configuración + papelera
echo 'eval "$(bash-guard init bash)"' >> ~/.bashrc
# purga diaria (cron):
echo '17 3 * * * root /usr/local/bin/bash-guard trash purge --quiet' | sudo tee /etc/cron.d/bash-guard
```
