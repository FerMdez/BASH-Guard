# Compilación paso a paso

> 🌐 **Idioma:** Español · [English](Building.md)

## 1. Preparar el entorno

### Opción A — Rust de los repositorios (Debian/Ubuntu)

```bash
sudo apt update
sudo apt install -y cargo rustc build-essential dpkg-dev git
cargo --version     # se necesita Rust ≥ 1.85
```

### Opción B — rustup (versión más reciente)

```bash
sudo apt install -y build-essential dpkg-dev git curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

> **Windows + WSL**: todo funciona dentro de WSL (Ubuntu). Clona el repositorio en el sistema de
> ficheros de Linux (`/home/usuario/…`), no en `/mnt/c`, para que la compilación sea rápida.

## 2. Obtener el código

```bash
git clone https://github.com/FerMdez/BASH-Guard.git
cd BASH-Guard
```

## 3. Compilar

```bash
cargo build                # depuración → target/debug/bash-guard
cargo build --release      # optimizado (LTO, strip) → target/release/bash-guard (~2 MB)
```

## 4. Tests

```bash
cargo test
```

Cubren: parseo de opciones, `sudo`, cálculo de `chmod`, simulación de APT, configuración (plantilla
válida, edición que conserva comentarios, claves que faltan), papelera (poner, listar, restaurar,
conflictos, purga, IDs maliciosos, copia entre sistemas de ficheros), anchos de texto Unicode,
idiomas…

## 5. Probar sin instalar

```bash
# Configuración y papelera temporales (no tocan el sistema)
mkdir -p /tmp/bg/trash && chmod 1777 /tmp/bg/trash
sed 's#/var/lib/bash-guard/trash#/tmp/bg/trash#' packaging/config/config.toml > /tmp/bg/config.toml
export BASH_GUARD_CONFIG=/tmp/bg/config.toml

./target/release/bash-guard --help
./target/release/bash-guard explain "rm -rf /etc"

# Shell interactiva con el gancho cargado
bash --rcfile <(echo 'PS1="(bg) \$ "'; ./target/release/bash-guard init bash) -i
(bg) $ touch x && rm x          # aparece el aviso
(bg) $ exit
```

## 6. Generar el paquete

```bash
scripts/build-deb.sh
# → dist/bash-guard_1.0.0-1_amd64.deb (o _arm64.deb si compilas en una máquina ARM64)
sudo apt install ./dist/bash-guard_1.0.0-1_$(dpkg --print-architecture).deb
```

Ver [Empaquetado](ES-Empaquetado.md).

## 7. Multi-arquitectura: amd64 y arm64

bash-guard funciona igual en **amd64** (x86_64) y **arm64** (aarch64: Raspberry Pi 3/4/5 con SO de
64 bits, NAS ARM, AWS Graviton, Ampere…). En una máquina ARM64 basta con seguir los pasos
anteriores: se compila de forma nativa y se genera `bash-guard_<versión>_arm64.deb`.

### Compilación cruzada amd64 → arm64

```bash
rustup target add aarch64-unknown-linux-gnu     # requiere rustup (Opción B)
sudo apt install -y gcc-aarch64-linux-gnu
scripts/build-deb.sh --arch arm64               # target y enlazador se configuran solos
```

### Compilación cruzada arm64 → amd64

```bash
rustup target add x86_64-unknown-linux-gnu
sudo apt install -y gcc-x86-64-linux-gnu
scripts/build-deb.sh --arch amd64
```

### Ambas a la vez

```bash
scripts/build-deb.sh --arch all                 # → dist/*_amd64.deb y dist/*_arm64.deb
```

Probar el binario ARM en un PC x86 (opcional):

```bash
sudo apt install -y qemu-user
qemu-aarch64 -L /usr/aarch64-linux-gnu target/aarch64-unknown-linux-gnu/release/bash-guard --help
```

(Las versiones oficiales se compilan y prueban de forma **nativa** en amd64 y en arm64, ver
[Versiones y repositorio APT](ES-Publicacion.md).)

## 8. Compatibilidad con distribuciones antiguas

El `.deb` depende de la versión de glibc con la que se compila. Los paquetes oficiales se compilan
en **Debian 12** (glibc 2.36), por lo que funcionan en Debian 12+ y Ubuntu 24.04+. Para sistemas
más antiguos (p. ej. Ubuntu 22.04, glibc 2.35), compila en esa misma distribución o en un
contenedor de la más antigua que necesites:

```bash
docker run --rm -v "$PWD":/src -w /src rust:1-bullseye bash -c \
  'apt-get update && apt-get install -y dpkg-dev jq && scripts/build-deb.sh'
```

## Problemas conocidos

### `error: the compiler unexpectedly panicked` (ICE) con el rustc de la distribución

Algunas compilaciones de rustc empaquetadas por distribuciones (p. ej. 1.93 de Ubuntu 26.04) pueden
fallar al **mostrar** ciertos avisos largos. No es un error del código. Soluciones:

```bash
cargo build --message-format=short     # lo usa scripts/build-deb.sh
# o bien
RUSTFLAGS="--diagnostic-width=200" cargo build
# o usa rustup (Opción B)
```

### Ficheros con finales de línea de Windows (CRLF)

Si editas en Windows, `.gitattributes` fuerza LF. Si copiaste ficheros a mano:

```bash
sed -i 's/\r$//' scripts/*.sh packaging/debian/* packaging/shell/*
```
