# Versiones y repositorio APT

> 🌐 **Idioma:** Español · [English](Releases.md)

## Política de versiones

- bash-guard sigue [Semantic Versioning](https://semver.org/lang/es/): `MAYOR.MENOR.PARCHE`.
  - **PARCHE**: correcciones, sin cambios de comportamiento.
  - **MENOR**: funciones nuevas compatibles hacia atrás (nuevos analizadores, nuevas opciones).
  - **MAYOR**: cambios incompatibles (claves de configuración renombradas, comportamiento por defecto
    distinto…), siempre explicados en las notas de la versión.
- La versión vive en un solo sitio: `package.version` de `Cargo.toml`. Las etiquetas (`vX.Y.Z`), las
  *releases* de GitHub y los paquetes Debian (`X.Y.Z-1`) se derivan de ella.
- Las versiones preliminares (`X.Y.Z-rc.N`) se publican como *pre-release* en GitHub (paquete
  `X.Y.Z~rc.N-1`) y **nunca** en la suite `stable` del repositorio APT.
- Cada versión tiene su sección en [`CHANGELOG.md`](https://github.com/FerMdez/BASH-Guard/blob/master/CHANGELOG.md)
  (formato *Keep a Changelog*), que también se usa para generar `changelog.Debian`.

## Qué se publica en cada versión

| Artefacto | Dónde |
|---|---|
| Commit y etiqueta `vX.Y.Z` **firmados** (OpenPGP, *Verified* en GitHub) | Repositorio |
| `bash-guard_X.Y.Z-1_amd64.deb`, `bash-guard_X.Y.Z-1_arm64.deb` | Release + repositorio APT |
| `bash-guard-X.Y.Z-linux-{amd64,arm64}.tar.gz` (binario portable) | Release |
| `SHA256SUMS` + `SHA256SUMS.asc` (firma separada) | Release |
| `bash-guard-archive-keyring_<fecha>_all.deb` (solo cuando cambian las claves) | Repositorio APT |

Antes de publicar, cada versión pasa por:

1. tests unitarios, *clippy*, *shellcheck* y una prueba de humo del binario;
2. comprobación de la coherencia de metadatos (`scripts/check-release.sh`) y de que **todas** las
   dependencias enlazadas estáticamente tienen licencias compatibles con GPL-3.0
   (`scripts/third-party-licenses.sh --check`);
3. compilación **nativa** en amd64 y en arm64 sobre Debian 12, con `lintian` sin errores;
4. pruebas del ciclo de vida completo en contenedores limpios de **Debian 12, Debian 13 y Ubuntu
   24.04** en ambas arquitecturas: instalación, **actualización desde la versión publicada**,
   reinstalación, desinstalación (conservando la configuración) y purga (sin restos)
   (`scripts/test-deb-lifecycle.sh`).

Si algo falla, **no se publica nada**.

## El repositorio APT

URL: **<https://fermdez.github.io/BASH-Guard>** (suite `stable`, componente `main`,
arquitecturas `amd64` y `arm64`). Instrucciones de uso en [Instalación](ES-Instalacion.md).

```text
https://fermdez.github.io/BASH-Guard/
├── dists/stable/{Release,InRelease,Release.gpg}        firmados (SHA-256/SHA-512)
├── dists/stable/main/binary-{amd64,arm64}/Packages{,.gz,.xz}
├── pool/main/b/bash-guard/*.deb                        se conservan las versiones anteriores
├── pool/main/b/bash-guard-archive-keyring/*.deb
├── bash-guard-archive-keyring.{gpg,asc}                clave pública para los clientes
└── index.html                                          instrucciones y huellas
```

- Los ficheros publicados son **inmutables**: una versión ya publicada nunca cambia de contenido
  (si hiciera falta, se publica una revisión nueva).
- Las versiones anteriores se mantienen, de modo que puedes volver atrás:
  `sudo apt install bash-guard=1.0.0-1`.

## Claves de firma y su rotación

| Clave | Uso |
|---|---|
| Clave del repositorio APT | Firma `Release`/`InRelease` y `SHA256SUMS`. Se distribuye en `bash-guard-archive-keyring` |
| Clave del mantenedor | Firma commits y etiquetas (*Verified* en GitHub) |

Política:

- Las claves tienen **fecha de caducidad** (máximo 2 años) y se **prorrogan** con al menos 90 días
  de antelación. Una clave prorrogada sigue siendo la misma (misma huella): solo cambia su fecha.
- Para sustituir una clave se sigue un periodo de transición: primero se publica
  `bash-guard-archive-keyring` con **la clave antigua y la nueva**, el repositorio se firma con
  **ambas** durante al menos un ciclo de versiones y, finalmente, se retira la antigua.
- Si instalas `bash-guard-archive-keyring` y lo usas en `Signed-By` (ver
  [Instalación](ES-Instalacion.md#rotación-de-claves-automática-opcional-recomendado)), todo esto es
  transparente para ti.
- Si una clave se viera comprometida, se publicaría su certificado de revocación, se anunciaría en el
  repositorio y en la web, y se firmaría todo de nuevo con una clave nueva.

## Comprobaciones

```bash
curl -s https://fermdez.github.io/BASH-Guard/dists/stable/InRelease | head
apt-cache policy bash-guard
```

| Error de `apt update` | Causa / solución |
|---|---|
| `NO_PUBKEY …` | Falta la clave en la ruta de `Signed-By`, o la ruta está mal escrita |
| `The following signatures were invalid: EXPKEYSIG …` | Tu copia de la clave caducó: vuelve a descargarla (paso 1 de [Instalación](ES-Instalacion.md)) o instala `bash-guard-archive-keyring` |
| `The repository … is not signed` | La URL no es la del repositorio oficial |
| `404 Not Found` | URL o suite incorrecta (`stable`) |
| `Conflicting values set for option Signed-By` | Tienes a la vez `bash-guard.list` y `bash-guard.sources`: borra uno |

## Publicar tu propio repositorio

Si mantienes una versión modificada, los mismos scripts te sirven:

```bash
scripts/build-deb.sh --arch all
scripts/build-keyring-deb.sh mi-clave-publica.asc
scripts/build-apt-repo.sh ./apt-repo <ID_DE_TU_CLAVE>
# Sube ./apt-repo a cualquier servidor web estático (nginx, S3, GitHub Pages…)
```

`build-apt-repo.sh` genera `Packages{,.gz,.xz}`, `Release` (SHA-256 y SHA-512), lo firma
(`Release.gpg` + `InRelease`) con una o varias claves y exporta el anillo público.

## Alternativas

| Opción | Notas |
|---|---|
| **Launchpad PPA** (Ubuntu) | Requiere paquete fuente (`debian/` con debhelper) y compilación **sin red** (*vendoring* de las crates: `cargo vendor`) |
| **Debian oficial** | Requiere un *Debian Developer* patrocinador y empaquetar cada crate de Rust en Debian; proceso largo |
| **aptly / reprepro** | Herramientas para repositorios grandes con varias distribuciones |
