# Empaquetado `.deb`

> 🌐 **Idioma:** Español · [English](Packaging.md)

El paquete se genera con **`scripts/build-deb.sh`**, que usa directamente `dpkg-deb` (no requiere
`debhelper` ni `cargo-deb`).

```bash
scripts/build-deb.sh                     # compila + empaqueta para la arquitectura local
scripts/build-deb.sh --no-build          # reutiliza target/release
scripts/build-deb.sh --arch arm64        # compilación cruzada a arm64 (target deducido)
scripts/build-deb.sh --arch amd64        # compilación cruzada a amd64 desde una máquina ARM
scripts/build-deb.sh --arch all          # amd64 + arm64 (equivale a --arch amd64,arm64)
scripts/build-deb.sh --target aarch64-unknown-linux-gnu   # arquitectura deducida del target
DEB_REVISION=2 scripts/build-deb.sh      # bash-guard_1.0.0-2_<arch>.deb
DEB_MAINTAINER="Nombre <correo@dominio>" scripts/build-deb.sh
BG_STRICT=1 scripts/build-deb.sh         # modo publicación: cualquier aviso es un error
```

Requisitos: `cargo`, `dpkg-dev`, `binutils` (`readelf`) y `jq` (para el fichero `copyright`).

## Multi-arquitectura

| Debian | Target de Rust | Enlazador cruzado | Soporte |
|---|---|---|---|
| `amd64` | `x86_64-unknown-linux-gnu` | `x86_64-linux-gnu-gcc` | oficial |
| `arm64` | `aarch64-unknown-linux-gnu` | `aarch64-linux-gnu-gcc` | oficial |
| `armhf` | `armv7-unknown-linux-gnueabihf` | `arm-linux-gnueabihf-gcc` | sin garantías |
| `i386` | `i686-unknown-linux-gnu` | `i686-linux-gnu-gcc` | sin garantías |
| `riscv64` | `riscv64gc-unknown-linux-gnu` | `riscv64-linux-gnu-gcc` | sin garantías |

Cuando la arquitectura pedida no es la del equipo, el script:

1. deduce el target de Rust (y lo añade con `rustup target add` si `rustup` está disponible);
2. configura `CARGO_TARGET_<TRIPLE>_LINKER` con `<triple>-gcc` si no lo has definido tú;
3. comprueba con `readelf` que el binario es de la arquitectura correcta antes de empaquetarlo;
4. calcula las dependencias **exactas** leyendo el propio ELF (versión mínima de glibc y de
   `libgcc-s1` según los símbolos usados), ya que `dpkg-shlibdeps` solo funciona para la
   arquitectura local.

El código no contiene nada específico de x86: solo usa la API de `libc` con tipos portables
(`c_char`, `time_t`…), por lo que se comporta igual en amd64 y arm64.

> No existe un paquete `Architecture: all` de bash-guard porque contiene un binario compilado. El
> único paquete `all` del proyecto es `bash-guard-archive-keyring` (solo contiene claves públicas).

## Estructura del repositorio relacionada

```text
packaging/
├── config/config.toml                 plantilla de la configuración maestra (también embebida en el binario)
├── shell/bash-guard.bash              gancho para shells interactivas
├── shell/profile.sh                   → /etc/profile.d/bash-guard.sh
├── completion/bash-guard              autocompletado
├── systemd/bash-guard-purge.service   purga diaria (oneshot, sandbox)
├── systemd/bash-guard-purge.timer
├── cron/bash-guard                    → /etc/cron.daily/bash-guard (si no hay systemd)
├── man/bash-guard.1                   página de manual
├── debian/{postinst,prerm,postrm}     scripts de mantenedor
├── keyrings/                          clave pública del repositorio APT
└── lintian-overrides.txt              avisos de lintian justificados
scripts/
├── build-deb.sh                       paquete binario (amd64/arm64/…)
├── build-keyring-deb.sh               paquete bash-guard-archive-keyring (all)
├── build-apt-repo.sh                  repositorio APT firmado
├── third-party-licenses.sh            licencias de las crates enlazadas (comprobación + DEP-5)
├── check-release.sh                   coherencia de versión, CHANGELOG, manual, licencia
├── smoke-test.sh                      prueba rápida del binario sin instalarlo
└── test-deb-lifecycle.sh              instalar/actualizar/desinstalar/purgar en un contenedor limpio
```

## Qué hace `build-deb.sh`

1. Lee la versión de `Cargo.toml` (una versión preliminar `1.2.0-rc.1` pasa a `1.2.0~rc.1`, que
   Debian ordena **antes** que `1.2.0`).
2. `cargo build --release --locked`.
3. Monta el árbol en `target/deb/<paquete>/` con permisos correctos (`install -m`).
4. Documentación según la *Debian Policy* (§12.5, §12.7): manual y `README` comprimidos,
   `copyright` en formato DEP-5 **con todas las crates de Rust enlazadas estáticamente** y sus
   licencias, `changelog.gz` (upstream) y `changelog.Debian.gz` generado desde `CHANGELOG.md`.
5. Declara `conffiles` (`/etc/profile.d/bash-guard.sh`, `/etc/cron.daily/bash-guard`).
6. Calcula dependencias (`dpkg-shlibdeps` o lectura del ELF) + `bash (>= 4.4)` +
   `init-system-helpers` (para `deb-systemd-helper`).
7. Escribe `DEBIAN/control` (sección `admin`, `Recommends: bash-completion, bash-guard-archive-keyring`)
   y `DEBIAN/md5sums`.
8. Fechas reproducibles (`SOURCE_DATE_EPOCH` = fecha del último commit).
9. `dpkg-deb --root-owner-group -Zxz --build` → `dist/`.

### Licencias de terceros

```bash
scripts/third-party-licenses.sh --list    # crates incluidas en el binario
scripts/third-party-licenses.sh --check   # falla si alguna no es compatible con GPL-3.0
```

Solo se tienen en cuenta las crates que acaban **dentro** del binario (ni las de compilación ni las
macros procedurales). La lista de licencias admitidas está en el propio script.

### ¿Por qué `config.toml` no es un *conffile*?

Porque su contenido depende del sistema (idioma detectado). Lo crea `postinst` con
`bash-guard __install` **solo si no existe**, así que las actualizaciones nunca pisan los cambios
del administrador. `apt purge` lo elimina explícitamente en `postrm`.

## Scripts de mantenedor

| Script | Momento | Acciones |
|---|---|---|
| `postinst configure` | instalar / actualizar | `bash-guard __install` (config + papelera); bloque en `/etc/bash.bashrc` (idempotente, delimitado por `# >>> bash-guard >>>`); activa el temporizador con `deb-systemd-helper` (respetando que el administrador lo haya desactivado) |
| `prerm remove` | antes de desinstalar | detiene el temporizador |
| `postrm remove` | después de desinstalar | quita el bloque de `/etc/bash.bashrc` |
| `postrm purge` | `apt purge` | además olvida el estado del temporizador y borra `/var/lib/bash-guard` (papelera) y `/etc/bash-guard` |

Los scripts son `#!/bin/sh` con `set -e`, idempotentes, y en `postrm` solo usan herramientas de
paquetes *Essential* (`grep`, `sed`, coreutils), como exige la *Policy* (§6, §7.2).

## Comprobar el paquete

```bash
dpkg-deb --info dist/bash-guard_*.deb
dpkg-deb --contents dist/bash-guard_*.deb
lintian --suppress-tags-from-file packaging/lintian-overrides.txt dist/bash-guard_*.deb

# Ciclo de vida completo en contenedores limpios (instalar, reinstalar,
# desinstalar conservando la configuración, reinstalar, purgar sin restos)
for img in debian:12 debian:13 ubuntu:24.04; do
  docker run --rm -v "$PWD":/src -w /src "$img" \
    scripts/test-deb-lifecycle.sh dist/bash-guard_*_$(dpkg --print-architecture).deb
done

# …incluyendo la actualización desde la versión publicada en el repositorio APT
docker run --rm -v "$PWD":/src -w /src debian:12 scripts/test-deb-lifecycle.sh \
  dist/bash-guard_*_amd64.deb --from-repo https://fermdez.github.io/BASH-Guard \
  packaging/keyrings/bash-guard-archive-keyring.asc
```

## Versionado

1. Cambia `version` en `Cargo.toml` (SemVer).
2. Añade la sección `## [X.Y.Z] - AAAA-MM-DD` en `CHANGELOG.md`.
3. Actualiza la fecha/versión en `packaging/man/bash-guard.1`.
4. `cargo build` (actualiza `Cargo.lock`) y `scripts/check-release.sh` → ver
   [Versiones y repositorio APT](ES-Publicacion.md).
