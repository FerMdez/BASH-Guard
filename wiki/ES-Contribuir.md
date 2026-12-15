# Contribuir

> 🌐 **Idioma:** Español · [English](Contributing.md)

## Flujo

1. *Fork* + rama (`feature/analizador-podman`).
2. `cargo test` y `cargo clippy` sin errores; `shellcheck` en los scripts; `scripts/smoke-test.sh`.
3. Pull request describiendo el comportamiento nuevo (con un ejemplo de `bash-guard explain`).

Las *pull requests* se revisan y, una vez aceptadas, se incluyen en la siguiente versión.

## Añadir o mejorar un analizador

1. Elige la categoría en `src/analysis/` (o crea un módulo y regístralo en `analysis/mod.rs`, en
   `analyze()` y en `category_label()`).
2. Añade el comando a la plantilla `packaging/config/config.toml`.
3. Implementa una función que devuelva un `Verdict`:

```rust
fn mi_comando(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "o", &["output"]);     // opciones con valor
    if p.has_long("help") || p.operands.is_empty() {
        return Verdict::Safe;                               // solo lectura → no preguntar
    }
    let mut a = Analysis::new("disk", Risk::High, trf!(
        "Do something with {}", "Hacer algo con {}", p.operands[0]));
    a.summary(tr!("What the options mean.", "Qué significan las opciones."));
    a.effect(1, Tone::Bad, tr!("what will be lost", "qué se perderá"));
    a.warn(tr!("Something dangerous.", "Algo peligroso."));
    a.tip(tr!("A safer alternative.", "Una alternativa más segura."));
    ctx.lockout_warning(&mut a);                            // si puede cortar el SSH
    Verdict::Risky(a)
}
```

Reglas:

- **Nunca** ejecutes nada que modifique el sistema para simular. Usa `util::probe` /
  `util::run_cmd` (con timeout) solo con modos de solo lectura o *dry-run*.
- Devuelve `Verdict::Safe` para consultas (`list`, `status`, `--help`, `--dry-run`…).
- Mantén los textos cortos; la tarjeta ajusta las líneas automáticamente.
- Añade tests unitarios para el parseo.

## Dependencias

Las crates nuevas deben tener una licencia compatible con GPL-3.0: `scripts/third-party-licenses.sh
--check` falla en caso contrario. Mantén las dependencias al mínimo; mejor la biblioteca estándar.

## Traducciones

Todos los textos se escriben con ambas variantes:

```rust
tr!("English text", "Texto en español")
trf!("Deleted {} files", "Borrados {} ficheros", n)
```

Para añadir un tercer idioma habría que ampliar `i18n::Lang` y las macros (p. ej. a una tabla por
clave). Las propuestas son bienvenidas.

La documentación (esta wiki) también es bilingüe: páginas en inglés (`Pagina.md`) y sus clones en
español (`ES-Pagina.md`). Si cambias una, actualiza las dos.

## Estilo

- `cargo fmt` (ancho 120 permitido en literales de texto).
- Sin `unwrap()` en rutas que dependan de datos externos.
- Mensajes en imperativo y sin jerga innecesaria: los lee alguien con prisa en un servidor en
  producción.
