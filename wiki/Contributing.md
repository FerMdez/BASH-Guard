# Contributing

> 🌐 **Language:** English · [Español](ES-Contribuir.md)

## Workflow

1. *Fork* + branch (`feature/podman-analyzer`).
2. `cargo test` and `cargo clippy` without errors; `shellcheck` on the scripts; `scripts/smoke-test.sh`.
3. Pull request describing the new behaviour (with an example of `bash-guard explain`).

Pull requests are reviewed and, once accepted, included in the next release.

## Adding or improving an analyzer

1. Pick the category in `src/analysis/` (or create a module and register it in `analysis/mod.rs`,
   in `analyze()` and in `category_label()`).
2. Add the command to the template `packaging/config/config.toml`.
3. Implement a function that returns a `Verdict`:

```rust
fn my_command(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "o", &["output"]);     // options that take a value
    if p.has_long("help") || p.operands.is_empty() {
        return Verdict::Safe;                               // read-only → do not ask
    }
    let mut a = Analysis::new("disk", Risk::High, trf!(
        "Do something with {}", "Hacer algo con {}", p.operands[0]));
    a.summary(tr!("What the options mean.", "Qué significan las opciones."));
    a.effect(1, Tone::Bad, tr!("what will be lost", "qué se perderá"));
    a.warn(tr!("Something dangerous.", "Algo peligroso."));
    a.tip(tr!("A safer alternative.", "Una alternativa más segura."));
    ctx.lockout_warning(&mut a);                            // if it may cut SSH
    Verdict::Risky(a)
}
```

Rules:

- **Never** run anything that modifies the system to simulate. Use `util::probe` / `util::run_cmd`
  (with timeout) only with read-only or *dry-run* modes.
- Return `Verdict::Safe` for queries (`list`, `status`, `--help`, `--dry-run`…).
- Keep the texts short; the card wraps lines automatically.
- Add unit tests for the parsing.

## Dependencies

New crates must have a GPL-3.0-compatible licence: `scripts/third-party-licenses.sh --check` fails
otherwise. Keep the dependency list minimal; prefer the standard library.

## Translations

Every text is written in both variants:

```rust
tr!("English text", "Texto en español")
trf!("Deleted {} files", "Borrados {} ficheros", n)
```

Adding a third language would require extending `i18n::Lang` and the macros (e.g. to a table per
key). Proposals are welcome.

The documentation (this wiki) is bilingual as well: English pages (`Page.md`) and their Spanish
clones (`ES-Page.md`). Please update both when you change one.

## Style

- `cargo fmt` (width 120 allowed in string literals).
- No `unwrap()` on paths that depend on external data.
- Messages in the imperative and without unnecessary jargon: they are read by someone in a hurry on
  a production server.
