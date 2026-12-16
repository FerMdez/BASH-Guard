# Instalación

> 🌐 **Idioma:** Español · [English](Installation.md)

## Requisitos

| Requisito | Detalle |
|---|---|
| Sistema | **Debian 12+** o **Ubuntu 24.04+** (y derivadas: Raspberry Pi OS, Proxmox VE, OpenMediaVault, TrueNAS SCALE…) |
| Arquitectura | `amd64` (x86_64) o `arm64` (aarch64: Raspberry Pi 3/4/5 con SO de 64 bits, NAS ARM, AWS Graviton, Ampere…) |
| Shell | Bash ≥ 4.4 |
| Opcional | `bash-completion` (recomendado), systemd (si no hay, se usa cron) |

> Los paquetes se compilan contra glibc 2.36 (Debian 12). En sistemas más antiguos, compila desde
> el código: ver [Compilación](ES-Compilacion.md).

## Opción A — Repositorio APT firmado (recomendada)

Así recibirás las actualizaciones con `apt upgrade`.

```bash
# 1. Clave pública del repositorio
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/bash-guard-archive-keyring.gpg > /dev/null

# 2. Añadir el repositorio (formato deb822)
sudo tee /etc/apt/sources.list.d/bash-guard.sources > /dev/null <<'EOF'
Types: deb
URIs: https://fermdez.github.io/BASH-Guard
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/bash-guard-archive-keyring.gpg
EOF

# 3. Instalar
sudo apt update
sudo apt install bash-guard
```

### Comprobar la clave

Antes del paso 3 puedes comprobar la huella de la clave descargada:

```bash
gpg --show-keys /etc/apt/keyrings/bash-guard-archive-keyring.gpg
```

La huella debe coincidir con la publicada en la página del repositorio
(<https://fermdez.github.io/BASH-Guard/>) y en las notas de cada *release*.

### Rotación de claves automática (opcional, recomendado)

```bash
sudo apt install bash-guard-archive-keyring
sudo sed -i 's#/etc/apt/keyrings/bash-guard-archive-keyring.gpg#/usr/share/keyrings/bash-guard-archive-keyring.gpg#' \
  /etc/apt/sources.list.d/bash-guard.sources
sudo rm /etc/apt/keyrings/bash-guard-archive-keyring.gpg
```

A partir de entonces, cuando la clave del repositorio se prorrogue o se sustituya, la nueva llegará
sola con `apt upgrade`.

### Sistemas con el formato clásico `.list`

```bash
echo "deb [signed-by=/etc/apt/keyrings/bash-guard-archive-keyring.gpg] https://fermdez.github.io/BASH-Guard stable main" \
  | sudo tee /etc/apt/sources.list.d/bash-guard.list
```

## Opción B — Paquete `.deb` de una release

Descarga el `.deb` de tu arquitectura desde la
[página de releases](https://github.com/FerMdez/BASH-Guard/releases/latest) y, opcionalmente,
verifícalo:

```bash
curl -fsSLO https://github.com/FerMdez/BASH-Guard/releases/latest/download/SHA256SUMS
curl -fsSLO https://github.com/FerMdez/BASH-Guard/releases/latest/download/SHA256SUMS.asc
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg -o bash-guard-archive-keyring.gpg
gpg --no-default-keyring --keyring ./bash-guard-archive-keyring.gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS

sudo apt install ./bash-guard_*_$(dpkg --print-architecture).deb
```

(`apt install ./fichero.deb` resuelve dependencias; `dpkg -i` también funciona.)

## Opción C — Binario portable (`.tar.gz`)

Para distribuciones no Debian, cada release incluye `bash-guard-<versión>-linux-<arch>.tar.gz`
con el binario, el manual y el autocompletado. La integración en la shell y la purga programada
de la papelera deben configurarse a mano (ver [Arquitectura](ES-Arquitectura.md)).

## Opción D — Compilar desde el código

Ver [Compilación paso a paso](ES-Compilacion.md) y [Empaquetado](ES-Empaquetado.md).

## ¿Qué hace la instalación?

El script `postinst` del paquete:

1. **Crea el fichero maestro** `/etc/bash-guard/config.toml` (si no existe).
   - Detecta el idioma del sistema (`LANG`, `LC_ALL`, `LC_MESSAGES`, `/etc/default/locale`): si es
     **español** (`es_*`), deja `language = "es"`; en cualquier otro caso, `"en"`.
   - Si ya existía (actualización), **no lo toca**.
2. **Crea la papelera** `/var/lib/bash-guard/trash` con permisos `1777` (como `/tmp`); cada usuario
   tendrá dentro su carpeta privada `0700`.
3. **Activa el gancho de Bash** añadiendo un bloque delimitado a `/etc/bash.bashrc`:
   ```bash
   # >>> bash-guard >>>
   if [ -r /usr/share/bash-guard/bash-guard.bash ]; then
       . /usr/share/bash-guard/bash-guard.bash
   fi
   # <<< bash-guard <<<
   ```
   y además instala `/etc/profile.d/bash-guard.sh` para las shells de login.
4. **Programa la limpieza diaria** de la papelera:
   - con systemd: `bash-guard-purge.timer` (diario, con retardo aleatorio de hasta 1 h y `Persistent=true`);
   - sin systemd: `/etc/cron.daily/bash-guard`.
   - Si desactivas el temporizador (`systemctl disable bash-guard-purge.timer`), las actualizaciones
     respetan tu decisión.
5. Instala el **autocompletado** (`/usr/share/bash-completion/completions/bash-guard`) y la página
   de manual (`man bash-guard`).
6. Ofrece el **alias `bashguard`** (`/usr/bin/bashguard` → `bash-guard`), con su propio
   autocompletado y página de manual (`man bashguard`).

### Ficheros instalados

| Ruta | Función |
|---|---|
| `/usr/bin/bash-guard` | Binario (Rust) |
| `/usr/bin/bashguard` | Alias de `bash-guard` (enlace simbólico): ambos nombres funcionan igual |
| `/etc/bash-guard/config.toml` | Configuración maestra (generada en la instalación) |
| `/usr/share/bash-guard/bash-guard.bash` | Gancho para shells interactivas |
| `/usr/share/bash-guard/config.toml.default` | Copia de referencia de la configuración por defecto |
| `/etc/profile.d/bash-guard.sh` | Carga del gancho en shells de login |
| `/usr/lib/systemd/system/bash-guard-purge.{service,timer}` | Purga diaria |
| `/etc/cron.daily/bash-guard` | Purga diaria si no hay systemd |
| `/usr/share/bash-completion/completions/bash-guard` | Autocompletado |
| `/usr/share/man/man1/bash-guard.1.gz` | Manual |
| `/usr/share/doc/bash-guard/` | `copyright` (incluye las licencias de las dependencias), `changelog` |
| `/var/lib/bash-guard/trash/` | Papelera |

## Verificar

Abre un **terminal nuevo** (las shells que ya estaban abiertas no cargan el gancho) y:

```bash
bash-guard status
```

Debe mostrar `Esta shell: ✔ protegida`. Prueba sin riesgo:

```bash
touch /tmp/prueba.txt
rm /tmp/prueba.txt        # aparece el aviso → pulsa ENTER (cancela)
ls /tmp/prueba.txt        # sigue ahí
```

### Autocompletado

```text
$ bash-g<TAB>            →  bash-guard
$ bash-guard tr<TAB>     →  bash-guard trash
$ bash-guard trash <TAB> →  list restore info delete empty put purge setup path
```

## Actualizar

```bash
sudo apt update && sudo apt upgrade
```

Tu configuración y tu papelera se conservan.

## Desinstalar

```bash
sudo apt remove bash-guard   # quita el programa y el gancho; CONSERVA configuración y papelera
sudo apt purge bash-guard    # además borra /etc/bash-guard y /var/lib/bash-guard (¡la papelera!)

# y, si ya no quieres el repositorio:
sudo rm /etc/apt/sources.list.d/bash-guard.sources /etc/apt/keyrings/bash-guard-archive-keyring.gpg
sudo apt purge bash-guard-archive-keyring   # si lo instalaste
```

> ⚠️ Antes de `purge`, revisa la papelera (`sudo bash-guard trash list --all`) y restaura lo que
> necesites.
