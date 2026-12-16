<div align="center">

<img src="media/logos/Emblema_Bash-Guard.png" alt="Logotipo de bash-guard" width="200">

# BASH-Guard

**Una red de seguridad para comandos críticos en servidores y NAS Linux.**
Explica, simula y pide confirmación *antes* de que se ejecute un comando peligroso.

[![Release](https://img.shields.io/github/v/release/FerMdez/BASH-Guard?sort=semver&display_name=tag&logo=github)](https://github.com/FerMdez/BASH-Guard/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/FerMdez/BASH-Guard/ci.yml?branch=master&logo=githubactions&logoColor=white&label=CI)](https://github.com/FerMdez/BASH-Guard/actions/workflows/ci.yml)
[![Licencia: GPL-3.0](https://img.shields.io/badge/licencia-GPL--3.0-blue?logo=gnu)](LICENSE)
[![Repositorio APT](https://img.shields.io/badge/APT-repositorio%20firmado-A81D33?logo=debian&logoColor=white)](https://fermdez.github.io/BASH-Guard/)
[![Arquitecturas](https://img.shields.io/badge/arch-amd64%20%7C%20arm64-informational?logo=linux&logoColor=white)](#-instalación)
[![Rust](https://img.shields.io/badge/rust-%E2%89%A5%201.85-orange?logo=rust)](https://www.rust-lang.org/)
[![Descargas](https://img.shields.io/github/downloads/FerMdez/BASH-Guard/total?logo=github&label=descargas)](https://github.com/FerMdez/BASH-Guard/releases)
[![Último commit](https://img.shields.io/github/last-commit/FerMdez/BASH-Guard/master?label=%C3%BAltimo%20commit)](https://github.com/FerMdez/BASH-Guard/commits/master)

[![Web](https://img.shields.io/badge/web-bash--guard.fermdez.net-2ea44f?logo=googlechrome&logoColor=white)](https://bash-guard.fermdez.net/)
[![Documentación](https://img.shields.io/badge/docs-wiki-8A2BE2?logo=gitbook&logoColor=white)](https://github.com/FerMdez/BASH-Guard/wiki/ES-Home)
[![Patrocinar](https://img.shields.io/badge/patrocinar-%E2%9D%A4-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/FerMdez)
[![GitHub Sponsors](https://img.shields.io/github/sponsors/FerMdez?logo=githubsponsors&label=patrocinadores&color=ea4aaa)](https://github.com/sponsors/FerMdez)

🌐 **[bash-guard.fermdez.net](https://bash-guard.fermdez.net/)** · 📚 **[Documentación](https://github.com/FerMdez/BASH-Guard/wiki/ES-Home)** · 💖 **[Patrocinar](https://github.com/sponsors/FerMdez)**

[English](README.md) · **Español**

</div>

---

**BASH-Guard** intercepta los comandos críticos que se escriben en una sesión interactiva de Bash (`rm`,
cambios de cortafuegos y de red, desinstalación de paquetes, parada de servicios, formateo de
discos, reinicios, edición de configuración crítica…). **Después de pulsar ENTER y antes de que se
ejecute nada**, muestra:

- ⚠️ **qué va a hacer el comando**, en lenguaje claro;
- ◉ **una simulación** de las consecuencias (ficheros y tamaños que desaparecerían, paquetes que APT
  eliminaría, servicios que dependen del que paras, si tu sesión SSH podría cortarse…);
- 🚦 el **nivel de riesgo** (bajo → crítico), advertencias y consejos;
- ❓ una **confirmación** que por defecto es **No** y, en los borrados, una tercera opción:
  **mover a la papelera** (se purga automáticamente a los 30 días, configurable).

```text
admin@nas01 $ rm -r proyecto notas.txt
╭─ ◆ bash-guard ─────────────────────────────────────────── ■■■■□ RIESGO ALTO
│
│
│  ▲ QUÉ VA A HACER ESTE COMANDO
│      ➜ Eliminar permanentemente 2 elementos
│      • rm borra los ficheros de inmediato. NO usa papelera…
│
│  ◉ SIMULACIÓN — qué pasaría
│      • proyecto/ — directorio · modificado hace 4 s · propietario admin
│         └ 1.204 ficheros · 87 carpetas · 2,3 GiB
│         └ "proyecto" y todo su contenido quedarán inaccesibles
│      • notas.txt — fichero · 9 B · 1 línea · modificado hace 4 s · propietario admin
│
├──────────────────────────────────────────────────────────────────────────
│  ℹ ELIGE UNA OPCIÓN
│      [s] Sí — ejecutar el comando tal y como se ha escrito
│      [N] No — cancelarlo por completo; no se ejecuta nada (por defecto, ENTER)
│      [p] Papelera — en vez de borrar, MOVER los elementos a la papelera…
╰─▶ ¿Continuar? [s/N/p]:
```

## ✨ Características

| | |
|---|---|
| 🧠 **Entiende el comando** | 15 analizadores (borrado, cortafuegos, red, paquetes, servicios, energía, discos, permisos, usuarios, procesos, sobrescritura, configuración, cron, contenedores, kernel) deciden si *esa invocación concreta* es crítica: `systemctl status` nunca pregunta, `systemctl stop ssh` sí. |
| 🔬 **Simulaciones reales de solo lectura** | `apt-get -s`, `find` sin `-delete`, previsualización de `sed`, recorrido de directorios, puntos de montaje, unidades systemd dependientes, detección de bloqueo SSH… Nunca se ejecuta nada destructivo para simular. |
| ♻️ **Papelera** | Privada por usuario, restauración por número/nombre/ruta, purga automática (temporizador systemd o cron). |
| 🔐 **Funciona con `sudo`** | Pregunta **antes** de que `sudo` pida la contraseña. |
| 🛟 **Falla de forma segura** | Sin terminal → se cancela. Configuración rota → valores por defecto. Error de un analizador → aviso genérico, nunca «ejecutar sin preguntar». |
| ⚙️ **Un único fichero de configuración** | `/etc/bash-guard/config.toml`, validado, editable desde la CLI conservando los comentarios. Reglas personalizadas. |
| 🌍 **Inglés y español** | Detectado a partir del idioma del sistema. |
| 📜 **Auditoría** | Cada decisión queda en syslog: `journalctl -t bash-guard`. |
| 🚀 **Sin sobrecarga** | Los comandos no vigilados nunca arrancan bash-guard. Scripts, cron y automatizaciones no se ven afectados. |

## 📦 Instalación

Requisitos: **Debian 12+** o **Ubuntu 24.04+** (y derivadas: Raspberry Pi OS, Proxmox VE,
OpenMediaVault, TrueNAS SCALE…), arquitectura **amd64** o **arm64**, Bash ≥ 4.4.

### Desde el repositorio APT firmado (recomendado)

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://fermdez.github.io/BASH-Guard/bash-guard-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/bash-guard-archive-keyring.gpg > /dev/null
sudo tee /etc/apt/sources.list.d/bash-guard.sources > /dev/null <<'EOF'
Types: deb
URIs: https://fermdez.github.io/BASH-Guard
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/bash-guard-archive-keyring.gpg
EOF
sudo apt update && sudo apt install bash-guard
```

Las actualizaciones llegan después con `sudo apt upgrade`. Comprueba la huella de la clave y otras
opciones en la **[guía de instalación](https://github.com/FerMdez/BASH-Guard/wiki/ES-Instalacion)**.

### Desde un `.deb` de una release

Descárgalo de la **[última release](https://github.com/FerMdez/BASH-Guard/releases/latest)** (cada
release incluye un `SHA256SUMS` firmado) y ejecuta:

```bash
sudo apt install ./bash-guard_*_$(dpkg --print-architecture).deb
```

Después abre un **terminal nuevo** y ejecuta `bash-guard status`.

## ⚡ Referencia rápida

| Comando | Qué hace |
|---|---|
| `bash-guard --help` | Ayuda (también `-h`, `help`, `help trash`, `help config`, `help rules`) |
| `bash-guard status` | Estado de la protección, configuración, papelera, limpieza programada |
| `bash-guard explain "rm -rf /var/www"` | Muestra el aviso **sin** ejecutar nada |
| `bash-guard trash list` / `restore 1` | Papelera |
| `sudo bash-guard config set trash.retention_days 15` | Cambiar un ajuste |
| `sudo bash-guard rules add packages composer` | Vigilar otro comando |
| `sudo bash-guard lang en` | Cambiar a inglés |
| `command rm fichero` | Ejecutar el comando real una vez, saltándose bash-guard |

Configuración maestra: **`/etc/bash-guard/config.toml`** · Auditoría: **`journalctl -t bash-guard`**

## 📚 Documentación

La documentación completa está en la **[wiki del proyecto](https://github.com/FerMdez/BASH-Guard/wiki/ES-Home)**
(también navegable en la carpeta [`wiki/`](wiki/ES-Home.md)), en **español** e **inglés**:

| Usuarios y administradores | Desarrollo y mantenimiento | Ayuda |
|---|---|---|
| [Instalación](https://github.com/FerMdez/BASH-Guard/wiki/ES-Instalacion) | [Arquitectura](https://github.com/FerMdez/BASH-Guard/wiki/ES-Arquitectura) | [Preguntas frecuentes](https://github.com/FerMdez/BASH-Guard/wiki/ES-FAQ) |
| [Uso](https://github.com/FerMdez/BASH-Guard/wiki/ES-Uso) | [Compilación](https://github.com/FerMdez/BASH-Guard/wiki/ES-Compilacion) | [Seguridad y limitaciones](https://github.com/FerMdez/BASH-Guard/wiki/ES-Seguridad) |
| [Papelera](https://github.com/FerMdez/BASH-Guard/wiki/ES-Papelera) | [Empaquetado Debian](https://github.com/FerMdez/BASH-Guard/wiki/ES-Empaquetado) | |
| [Configuración](https://github.com/FerMdez/BASH-Guard/wiki/ES-Configuracion) | [Versiones y repositorio APT](https://github.com/FerMdez/BASH-Guard/wiki/ES-Publicacion) | |
| [Categorías y reglas](https://github.com/FerMdez/BASH-Guard/wiki/ES-Categorias-y-reglas) | [Contribuir](https://github.com/FerMdez/BASH-Guard/wiki/ES-Contribuir) | |
| [Referencia CLI](https://github.com/FerMdez/BASH-Guard/wiki/ES-Referencia-CLI) · [Idioma](https://github.com/FerMdez/BASH-Guard/wiki/ES-Idioma) · [Auditoría](https://github.com/FerMdez/BASH-Guard/wiki/ES-Auditoria) | | |

## 🔧 Compilar desde el código

```bash
sudo apt install cargo rustc dpkg-dev jq
cargo test
scripts/build-deb.sh                 # arquitectura local → dist/bash-guard_<versión>-1_<arch>.deb
scripts/build-deb.sh --arch arm64    # compilación cruzada (gcc-aarch64-linux-gnu + target de Rust)
scripts/build-deb.sh --arch all      # amd64 + arm64
```

Ver **[Compilación](https://github.com/FerMdez/BASH-Guard/wiki/ES-Compilacion)** y
**[Empaquetado](https://github.com/FerMdez/BASH-Guard/wiki/ES-Empaquetado)**.

## 🤝 Contribuir

Los informes de errores, las ideas de nuevos analizadores y las *pull requests* son bienvenidos: lee
antes la **[guía para contribuir](https://github.com/FerMdez/BASH-Guard/wiki/ES-Contribuir)**. Para
problemas de seguridad sigue la **[política de seguridad](SECURITY.md)**.

## 💖 Apoya el proyecto

bash-guard es software libre, desarrollado y mantenido en mi tiempo libre. Si te ha librado de un
mal día, considera **[patrocinarlo](https://github.com/sponsors/FerMdez)**: financia directamente
nuevos analizadores, pruebas en más hardware y el mantenimiento a largo plazo. ¡Darle una ⭐ al
repositorio también ayuda mucho!

## 📄 Licencia

Copyright © 2026 [Fernando Méndez Torrubiano](https://fermdez.net/).
Publicado bajo la **Licencia Pública General de GNU v3.0** (GPL-3.0-only) — ver [LICENSE](LICENSE).
Los cambios se recogen en el [CHANGELOG](CHANGELOG.md).
