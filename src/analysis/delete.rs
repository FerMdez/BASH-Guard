//! Deletion analyzer: rm, rmdir, unlink, shred, wipe, srm and find -delete.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{Analysis, Ctx, Risk, Tone, TrashPlan, Verdict};
use crate::args;
use crate::util::{self, display_path, fmt_ago, fmt_count, human_size};
use crate::{tr, trf};

/// Max operands described one by one.
const MAX_LISTED: usize = 8;
/// Global budget for recursive scans.
const SCAN_ENTRIES: u64 = 300_000;
const SCAN_MS: u64 = 1500;

pub fn analyze(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "rm" => rm(ctx),
        "rmdir" => rmdir(ctx),
        "unlink" => unlink(ctx),
        "shred" => shred(ctx),
        "wipe" | "srm" => wipe(ctx),
        "find" => find(ctx),
        _ => Verdict::Unknown,
    }
}

/// Facts about one deletion target.
pub struct Target {
    pub arg: String,
    pub path: PathBuf,
    pub meta: Option<std::fs::Metadata>,
}

impl Target {
    pub fn new(arg: &str) -> Target {
        let path = util::real_parent_path(arg);
        let meta = std::fs::symlink_metadata(arg).ok();
        Target { arg: arg.to_string(), path, meta }
    }

    pub fn exists(&self) -> bool {
        self.meta.is_some()
    }

    pub fn is_dir(&self) -> bool {
        self.meta.as_ref().map(|m| m.is_dir()).unwrap_or(false)
    }

}

/// One-line description of a file: "file · 2.3 KiB · 48 lines · modified 3 days ago · owner fer".
pub fn describe_meta(path: &Path, m: &std::fs::Metadata) -> String {
    let mut parts = vec![util::kind_name(m)];
    if m.is_file() {
        parts.push(human_size(m.len()));
        if let Some(n) = util::text_lines(path, 8 * 1024 * 1024) {
            parts.push(if n == 1 { tr!("1 line", "1 línea").into() } else { trf!("{} lines", "{} líneas", fmt_count(n as u64)) });
        }
    }
    parts.push(trf!("modified {}", "modificado {}", fmt_ago(m.mtime())));
    parts.push(trf!("owner {}", "propietario {}", util::user_name(m.uid())));
    parts.join(" · ")
}

/// Scans a directory and adds the simulation lines for its content.
fn describe_dir_tree(a: &mut Analysis, ctx: &Ctx, t: &Target, budget_ms: u64) -> util::DirStats {
    let st = util::walk_stats(&t.path, SCAN_ENTRIES, budget_ms);
    let mut desc = trf!(
        "{} files · {} folders · {}",
        "{} ficheros · {} carpetas · {}",
        fmt_count(st.files),
        fmt_count(st.dirs),
        human_size(st.bytes)
    );
    if st.links > 0 {
        desc.push_str(&trf!(" · {} links", " · {} enlaces", fmt_count(st.links)));
    }
    if st.truncated {
        desc = trf!("at least {} (scan stopped early, it is very big)", "al menos {} (análisis detenido, es muy grande)", desc);
    }
    a.effect(2, Tone::Muted, desc);
    if !st.largest.is_empty() && st.files > 1 {
        let list: Vec<String> = st
            .largest
            .iter()
            .map(|(p, s)| {
                let rel = p.strip_prefix(&t.path).unwrap_or(p);
                format!("{} ({})", rel.display(), human_size(*s))
            })
            .collect();
        a.effect(2, Tone::Muted, trf!("largest: {}", "más grandes: {}", list.join(", ")));
    }
    if !st.git_repos.is_empty() {
        a.raise(Risk::High);
        let list: Vec<String> = st.git_repos.iter().map(|p| display_path(p)).collect();
        a.warn(trf!(
            "It contains Git repositories ({}). Commits that were never pushed will be lost.",
            "Contiene repositorios Git ({}). Los commits que no se hayan subido se perderán.",
            list.join(", ")
        ));
    }
    if !st.mounts.is_empty() && !ctx_one_fs(ctx) {
        a.raise(Risk::Critical);
        let list: Vec<String> = st.mounts.iter().map(|p| display_path(p)).collect();
        a.warn(trf!(
            "There are MOUNTED filesystems inside ({}). rm -r would also delete the data stored on them (disks, NAS shares, network volumes).",
            "Hay sistemas de ficheros MONTADOS dentro ({}). rm -r también borraría los datos guardados en ellos (discos, recursos del NAS, volúmenes de red).",
            list.join(", ")
        ));
        a.tip(tr!(
            "Add --one-file-system to stay on the same filesystem, or unmount those paths first.",
            "Añade --one-file-system para no salir del mismo sistema de ficheros, o desmonta antes esas rutas."
        ));
    }
    if st.unreadable > 0 && !ctx.as_root {
        a.tip(trf!(
            "{} entries could not be read with your permissions; the real content may be bigger.",
            "{} entradas no se han podido leer con tus permisos; el contenido real puede ser mayor.",
            fmt_count(st.unreadable)
        ));
    }
    st
}

fn ctx_one_fs(ctx: &Ctx) -> bool {
    ctx.args.iter().any(|a| a == "--one-file-system")
}

/// Common checks for a path that is going to disappear.
fn path_checks(a: &mut Analysis, ctx: &Ctx, t: &Target) {
    let cfg = ctx.cfg;
    if cfg.is_protected(&t.path) {
        a.raise(Risk::Critical);
        a.warn(trf!(
            "{} is a PROTECTED system path. Deleting it can make the system unbootable or unusable.",
            "{} es una ruta PROTEGIDA del sistema. Borrarla puede dejar el sistema inutilizable o sin arrancar.",
            t.path.display()
        ));
    } else if cfg.is_critical_config(&t.path) {
        a.raise(Risk::High);
        a.warn(trf!(
            "{} is inside a critical configuration area. Services that depend on it may fail on their next restart.",
            "{} está en una zona de configuración crítica. Los servicios que dependan de ella pueden fallar en su próximo reinicio.",
            t.path.display()
        ));
    }
    if let Some(m) = util::mount_at(&t.path) {
        a.raise(Risk::Critical);
        a.warn(trf!(
            "{} is a MOUNT POINT ({} on {}). Its whole content lives on that device.",
            "{} es un PUNTO DE MONTAJE ({} en {}). Todo su contenido está en ese dispositivo.",
            t.path.display(),
            m.fstype,
            m.source
        ));
    }
    let cwd = util::cwd();
    if t.is_dir() && util::is_under(&cwd, &t.path) {
        a.warn(tr!(
            "Your current directory is inside it: your shell will be left in a deleted directory.",
            "Tu directorio actual está dentro: tu shell quedará en un directorio borrado."
        ));
    }
    let trash = Path::new(&cfg.trash.dir);
    if util::is_under(&t.path, trash) {
        a.warn(tr!(
            "This is inside the bash-guard trash: those items will be lost forever. Use `bash-guard trash` to manage it.",
            "Esto está dentro de la papelera de bash-guard: esos elementos se perderán para siempre. Usa `bash-guard trash` para gestionarla."
        ));
    }
    if let Some(m) = &t.meta {
        if m.is_file() && m.nlink() > 1 {
            a.tip(trf!(
                "{} has {} hard links: the content stays available through the other names.",
                "{} tiene {} enlaces duros: el contenido seguirá accesible desde los otros nombres.",
                t.arg,
                m.nlink()
            ));
        }
        if !ctx.as_root {
            let parent = t.path.parent().unwrap_or(Path::new("/"));
            if !util::access_ok(parent, libc::W_OK | libc::X_OK) {
                a.tip(trf!(
                    "You have no write permission on {}: the deletion of {} will probably fail (permission denied).",
                    "No tienes permiso de escritura en {}: el borrado de {} probablemente fallará (permiso denegado).",
                    parent.display(),
                    t.arg
                ));
            }
        }
    }
}

fn rm(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "", &[]);
    if p.has_long("help") || p.has_long("version") {
        return Verdict::Safe;
    }
    let recursive = p.has('r', "recursive") || p.has('R', "");
    let dir_flag = p.has('d', "dir");
    let force = p.has('f', "force");
    let no_preserve = p.has_long("no-preserve-root");
    if p.operands.is_empty() {
        return Verdict::Safe;
    }

    let targets: Vec<Target> = p.operands.iter().map(|o| Target::new(o)).collect();
    let existing: Vec<&Target> = targets.iter().filter(|t| t.exists()).collect();
    let cfg = ctx.cfg;
    if existing.is_empty() && !targets.iter().any(|t| t.path == Path::new("/")) {
        return Verdict::Safe; // nothing would be deleted
    }
    if !existing.is_empty() && existing.iter().all(|t| cfg.is_ignored(&t.path)) {
        return Verdict::Safe;
    }

    let n = existing.len();
    let action = if n == 1 {
        let t = existing[0];
        if t.is_dir() && recursive {
            trf!(
                "Permanently delete the directory \"{}\" and EVERYTHING inside it",
                "Eliminar permanentemente el directorio \"{}\" y TODO su contenido",
                t.arg
            )
        } else {
            trf!("Permanently delete \"{}\"", "Eliminar permanentemente \"{}\"", t.arg)
        }
    } else {
        trf!("Permanently delete {} items", "Eliminar permanentemente {} elementos", fmt_count(n as u64))
    };
    let mut a = Analysis::new("delete", Risk::Medium, action);
    a.summary(tr!(
        "rm removes files immediately. It does NOT use a recycle bin: once removed, the content cannot be recovered with normal tools.",
        "rm borra los ficheros de inmediato. NO usa papelera: una vez borrado, el contenido no se puede recuperar con herramientas normales."
    ));
    if recursive {
        a.summary(tr!(
            "-r: directories are deleted recursively, with all their files and subdirectories.",
            "-r: los directorios se borran de forma recursiva, con todos sus ficheros y subdirectorios."
        ));
    }
    if force {
        a.summary(tr!(
            "-f: no questions and no errors for missing files; write-protected files are deleted too.",
            "-f: sin preguntas ni errores por ficheros inexistentes; también se borran los protegidos contra escritura."
        ));
    }
    if p.has('i', "") || p.has('I', "") || p.has_long_prefix("interactive") {
        a.summary(tr!(
            "-i/-I: rm will also ask its own questions before deleting.",
            "-i/-I: rm también hará sus propias preguntas antes de borrar."
        ));
    }

    if targets.iter().any(|t| t.path == Path::new("/")) {
        a.raise(Risk::Critical);
        if no_preserve {
            a.warn(tr!(
                "--no-preserve-root with \"/\": this deletes THE WHOLE SYSTEM and every mounted disk.",
                "--no-preserve-root con \"/\": esto borra EL SISTEMA COMPLETO y todos los discos montados."
            ));
        } else {
            a.warn(tr!(
                "\"/\" is the root of the system. rm refuses it by default (--preserve-root), but this intent is extremely dangerous.",
                "\"/\" es la raíz del sistema. rm la rechaza por defecto (--preserve-root), pero la intención es extremadamente peligrosa."
            ));
        }
    }

    let mut trash_targets = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut total_files: u64 = 0;
    let mut budget = SCAN_MS;
    let mut listed = 0usize;
    let mut not_deleted = 0usize;

    for t in &targets {
        let show = listed < MAX_LISTED;
        let Some(m) = &t.meta else {
            if show {
                listed += 1;
                a.effect(
                    1,
                    Tone::Muted,
                    if force {
                        trf!("{} does not exist (ignored because of -f)", "{} no existe (se ignora por -f)", t.arg)
                    } else {
                        trf!("{} does not exist: rm will show an error", "{} no existe: rm mostrará un error", t.arg)
                    },
                );
            }
            continue;
        };
        path_checks(&mut a, ctx, t);
        if m.file_type().is_symlink() {
            let target = std::fs::read_link(&t.path).map(|p| p.display().to_string()).unwrap_or_default();
            if show {
                listed += 1;
                a.effect(1, Tone::Bad, trf!("{}  (symbolic link → {})", "{}  (enlace simbólico → {})", t.arg, target));
                a.effect(2, Tone::Muted, tr!(
                    "only the link is removed; the file it points to is not touched",
                    "solo se elimina el enlace; el fichero al que apunta no se toca"
                ));
            }
            trash_targets.push(t.path.clone());
        } else if m.is_dir() {
            if !recursive {
                let empty = std::fs::read_dir(&t.path).map(|mut d| d.next().is_none()).unwrap_or(false);
                if dir_flag && empty {
                    if show {
                        listed += 1;
                        a.effect(1, Tone::Bad, trf!("{}/  (empty directory)", "{}/  (directorio vacío)", t.arg));
                    }
                    trash_targets.push(t.path.clone());
                } else {
                    not_deleted += 1;
                    if show {
                        listed += 1;
                        a.effect(1, Tone::Muted, trf!(
                            "{}/ is a directory: it will NOT be deleted without -r (rm shows \"Is a directory\")",
                            "{}/ es un directorio: NO se borrará sin -r (rm mostrará \"Es un directorio\")",
                            t.arg
                        ));
                    }
                }
                continue;
            }
            a.raise(Risk::High);
            let started = std::time::Instant::now();
            if show {
                listed += 1;
                a.effect(1, Tone::Bad, format!("{}/  — {}", t.arg.trim_end_matches('/'), describe_meta(&t.path, m)));
                let st = describe_dir_tree(&mut a, ctx, t, budget);
                total_bytes += st.bytes;
                total_files += st.files;
                a.effect(2, Tone::Bad, trf!(
                    "\"{}\" and all of its content will become inaccessible",
                    "\"{}\" y todo su contenido quedarán inaccesibles",
                    t.arg
                ));
            } else {
                let st = util::walk_stats(&t.path, SCAN_ENTRIES, budget);
                total_bytes += st.bytes;
                total_files += st.files;
            }
            budget = budget.saturating_sub(started.elapsed().as_millis() as u64).max(100);
            trash_targets.push(t.path.clone());
        } else {
            total_bytes += m.len();
            total_files += 1;
            if show {
                listed += 1;
                a.effect(1, Tone::Bad, format!("{}  — {}", t.arg, describe_meta(&t.path, m)));
                a.effect(2, Tone::Bad, trf!(
                    "\"{}\" and its content will become inaccessible",
                    "\"{}\" y su contenido quedarán inaccesibles",
                    t.arg
                ));
            }
            if m.mode() & 0o222 == 0 && !force {
                a.summary(trf!(
                    "{} is write-protected: rm will ask before deleting it.",
                    "{} está protegido contra escritura: rm preguntará antes de borrarlo.",
                    t.arg
                ));
            }
            trash_targets.push(t.path.clone());
        }
    }
    if targets.len() > listed {
        a.effect(1, Tone::Muted, trf!(
            "… and {} more items",
            "… y {} elementos más",
            fmt_count((targets.len() - listed) as u64)
        ));
    }
    if targets.len() > 1 || total_files > 1 {
        a.effect(0, Tone::Warn, trf!(
            "In total: {} files, {} will be deleted",
            "En total: se borrarán {} ficheros, {}",
            fmt_count(total_files),
            human_size(total_bytes)
        ));
    }
    if not_deleted > 0 && trash_targets.is_empty() {
        a.risk = Risk::Low;
    }
    if n > 20 || total_files > 1000 || total_bytes > 1 << 30 {
        a.raise(Risk::High);
    }
    if !trash_targets.is_empty() && cfg.trash.enabled {
        a.trash = Some(TrashPlan { targets: trash_targets });
    }
    Verdict::Risky(a)
}

fn rmdir(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "", &[]);
    if p.operands.is_empty() || p.has_long("help") || p.has_long("version") {
        return Verdict::Safe;
    }
    let parents = p.has('p', "parents");
    let targets: Vec<Target> = p.operands.iter().map(|o| Target::new(o)).collect();
    if !targets.iter().any(|t| t.exists()) {
        return Verdict::Safe;
    }
    let mut a = Analysis::new(
        "delete",
        Risk::Low,
        trf!("Remove {} empty directories", "Eliminar {} directorios vacíos", targets.len()),
    );
    if targets.len() == 1 {
        a.action = trf!("Remove the empty directory \"{}\"", "Eliminar el directorio vacío \"{}\"", targets[0].arg);
    }
    a.summary(tr!(
        "rmdir only removes EMPTY directories; it never deletes files.",
        "rmdir solo elimina directorios VACÍOS; nunca borra ficheros."
    ));
    if parents {
        a.summary(tr!(
            "-p: the parent directories are removed too, if they become empty.",
            "-p: también se eliminan los directorios padre si quedan vacíos."
        ));
    }
    let mut trash = Vec::new();
    for t in targets.iter().take(MAX_LISTED) {
        if !t.is_dir() {
            a.effect(1, Tone::Muted, trf!("{}: not a directory, rmdir will fail", "{}: no es un directorio, rmdir fallará", t.arg));
            continue;
        }
        path_checks(&mut a, ctx, t);
        let empty = std::fs::read_dir(&t.path).map(|mut d| d.next().is_none()).unwrap_or(false);
        if empty {
            a.effect(1, Tone::Bad, trf!("{}/ will be removed", "{}/ se eliminará", t.arg));
            trash.push(t.path.clone());
        } else {
            a.effect(1, Tone::Muted, trf!(
                "{}/ is not empty: rmdir will refuse to remove it",
                "{}/ no está vacío: rmdir se negará a eliminarlo",
                t.arg
            ));
        }
    }
    if trash.is_empty() && a.risk < Risk::High {
        return Verdict::Safe;
    }
    Verdict::Risky(a)
}

fn unlink(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "", &[]);
    if p.operands.len() != 1 {
        return Verdict::Safe;
    }
    let t = Target::new(&p.operands[0]);
    let Some(m) = &t.meta else { return Verdict::Safe };
    let mut a = Analysis::new("delete", Risk::Medium, trf!("Permanently delete \"{}\"", "Eliminar permanentemente \"{}\"", t.arg));
    a.summary(tr!(
        "unlink removes a single file name directly (no recycle bin).",
        "unlink elimina directamente un único nombre de fichero (sin papelera)."
    ));
    path_checks(&mut a, ctx, &t);
    a.effect(1, Tone::Bad, format!("{}  — {}", t.arg, describe_meta(&t.path, m)));
    a.effect(2, Tone::Bad, trf!(
        "\"{}\" and its content will become inaccessible",
        "\"{}\" y su contenido quedarán inaccesibles",
        t.arg
    ));
    if !m.is_dir() && ctx.cfg.trash.enabled {
        a.trash = Some(TrashPlan { targets: vec![t.path.clone()] });
    }
    Verdict::Risky(a)
}

fn shred(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "nsx", &["iterations", "size", "random-source", "remove"]);
    if p.operands.is_empty() || p.has_long("help") || p.has_long("version") {
        return Verdict::Safe;
    }
    let remove = p.has('u', "") || p.has_long("remove") || p.has_long_prefix("remove=");
    let mut a = Analysis::new("delete", Risk::High, trf!(
        "Irreversibly overwrite (shred) {} item(s)",
        "Sobrescribir irreversiblemente (shred) {} elemento(s)",
        p.operands.len()
    ));
    a.summary(tr!(
        "shred overwrites the content several times with random data so that it can never be recovered, not even with forensic tools.",
        "shred sobrescribe el contenido varias veces con datos aleatorios para que no se pueda recuperar nunca, ni con herramientas forenses."
    ));
    if remove {
        a.summary(tr!("-u: the files are deleted afterwards.", "-u: después se borran los ficheros."));
    }
    for o in p.operands.iter().take(MAX_LISTED) {
        let t = Target::new(o);
        match &t.meta {
            None => {
                a.effect(1, Tone::Muted, trf!("{} does not exist", "{} no existe", o));
            }
            Some(m) => {
                use std::os::unix::fs::FileTypeExt;
                if m.file_type().is_block_device() {
                    a.raise(Risk::Critical);
                    a.warn(trf!(
                        "{} is a whole DEVICE: every partition and file on it will be destroyed.",
                        "{} es un DISPOSITIVO completo: se destruirán todas sus particiones y ficheros.",
                        o
                    ));
                    for mnt in util::mounts_of_device(&t.path) {
                        a.warn(trf!(
                            "It is mounted right now on {} ({}).",
                            "Está montado ahora mismo en {} ({}).",
                            mnt.target,
                            mnt.fstype
                        ));
                    }
                }
                path_checks(&mut a, ctx, &t);
                a.effect(1, Tone::Bad, format!("{}  — {}", o, describe_meta(&t.path, m)));
                a.effect(2, Tone::Bad, tr!(
                    "content destroyed forever (cannot be undone in any way)",
                    "contenido destruido para siempre (no se puede deshacer de ninguna forma)"
                ));
            }
        }
    }
    a.tip(tr!(
        "On SSDs, copy-on-write or journaled filesystems (btrfs, ZFS, ext4 data=journal) shred cannot guarantee that every old copy is overwritten.",
        "En SSD o sistemas de ficheros copy-on-write o con journal (btrfs, ZFS, ext4 data=journal) shred no garantiza sobrescribir todas las copias antiguas."
    ));
    Verdict::Risky(a)
}

fn wipe(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "", &[]);
    if p.operands.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("delete", Risk::High, trf!(
        "Securely erase {} item(s) with {}",
        "Borrar de forma segura {} elemento(s) con {}",
        p.operands.len(),
        ctx.name
    ));
    a.summary(tr!(
        "The content is overwritten and then deleted. It can never be recovered.",
        "El contenido se sobrescribe y después se borra. No se podrá recuperar nunca."
    ));
    for o in p.operands.iter().take(MAX_LISTED) {
        let t = Target::new(o);
        if let Some(m) = &t.meta {
            path_checks(&mut a, ctx, &t);
            a.effect(1, Tone::Bad, format!("{}  — {}", o, describe_meta(&t.path, m)));
            if m.is_dir() {
                a.raise(Risk::High);
                describe_dir_tree(&mut a, ctx, &t, SCAN_MS);
            }
        }
    }
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// find ... -delete / -exec rm
// ---------------------------------------------------------------------------

const DESTRUCTIVE_EXEC: &[&str] = &["rm", "shred", "unlink", "rmdir", "mv", "chmod", "chown", "truncate", "wipe", "srm", "dd"];

fn find(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    let has_delete = args.iter().any(|a| a == "-delete");
    // Detect -exec / -execdir / -ok / -okdir blocks.
    let mut execs: Vec<(usize, usize, String)> = Vec::new(); // (start, end_inclusive, program)
    let mut i = 0;
    while i < args.len() {
        if matches!(args[i].as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            let start = i;
            let prog = args.get(i + 1).cloned().unwrap_or_default();
            let mut j = i + 1;
            while j < args.len() && args[j] != ";" && args[j] != "+" {
                j += 1;
            }
            execs.push((start, j.min(args.len() - 1), prog));
            i = j + 1;
            continue;
        }
        i += 1;
    }
    let destructive: Vec<&(usize, usize, String)> = execs
        .iter()
        .filter(|(_, _, p)| {
            let base = Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            DESTRUCTIVE_EXEC.contains(&base.as_str()) || matches!(base.as_str(), "sh" | "bash" | "xargs")
        })
        .collect();
    if !has_delete && destructive.is_empty() {
        return Verdict::Safe;
    }

    let mut a = Analysis::new("delete", Risk::High, if has_delete {
        tr!("Delete every file that matches the find expression", "Borrar todos los ficheros que coincidan con la expresión de find").to_string()
    } else {
        let progs: Vec<&str> = destructive.iter().map(|(_, _, p)| p.as_str()).collect();
        trf!(
            "Run \"{}\" on every file that matches the find expression",
            "Ejecutar \"{}\" sobre cada fichero que coincida con la expresión de find",
            progs.join(", ")
        )
    });
    a.summary(tr!(
        "find walks the directory tree and applies the action to EVERY match, without asking (except -ok). A wrong pattern can delete far more than expected.",
        "find recorre el árbol de directorios y aplica la acción a CADA coincidencia sin preguntar (salvo -ok). Un patrón incorrecto puede borrar mucho más de lo esperado."
    ));
    if has_delete {
        let pos = args.iter().position(|a| a == "-delete").unwrap_or(0);
        let before_tests = args[..pos].iter().any(|a| a.starts_with('-') && a != "-L" && a != "-P" && a != "-H");
        if !before_tests {
            a.raise(Risk::Critical);
            a.warn(tr!(
                "-delete appears before any test: find will delete EVERYTHING under the starting points.",
                "-delete aparece antes de cualquier filtro: find borrará TODO lo que haya bajo los puntos de inicio."
            ));
        }
    }

    // Simulation: same expression with the destructive actions replaced by -print.
    let others_unsafe = execs.len() > destructive.len()
        || args.iter().any(|a| matches!(a.as_str(), "-fprint" | "-fprint0" | "-fprintf" | "-fls"));
    if others_unsafe {
        a.effect(1, Tone::Muted, tr!(
            "The expression has other actions, so it is not simulated for safety.",
            "La expresión tiene otras acciones, por seguridad no se simula."
        ));
        return Verdict::Risky(a);
    }
    let mut sim: Vec<String> = Vec::new();
    let mut k = 0;
    while k < args.len() {
        if let Some((_, end, _)) = destructive.iter().find(|(s, _, _)| *s == k) {
            sim.push("-print".into());
            k = end + 1;
            continue;
        }
        if args[k] == "-delete" {
            sim.push("-print".into());
        } else if args[k] != "-print" {
            sim.push(args[k].clone());
        }
        k += 1;
    }
    let sim_ref: Vec<&str> = sim.iter().map(|s| s.as_str()).collect();
    match util::run_cmd("find", &sim_ref, 3000) {
        Some(out) => {
            let mut lines: Vec<&str> = out.stdout.lines().collect();
            lines.dedup();
            let mut bytes = 0u64;
            for l in &lines {
                if let Ok(m) = std::fs::symlink_metadata(l) {
                    if m.is_file() {
                        bytes += m.len();
                    }
                }
            }
            if lines.is_empty() {
                a.effect(1, Tone::Good, tr!("Simulation: nothing matches right now.", "Simulación: ahora mismo no coincide nada."));
                a.risk = Risk::Low;
            } else {
                a.effect(0, Tone::Warn, trf!(
                    "{} matches right now ({} in files):",
                    "{} coincidencias ahora mismo ({} en ficheros):",
                    fmt_count(lines.len() as u64),
                    human_size(bytes)
                ));
                for l in lines.iter().take(MAX_LISTED) {
                    a.effect(1, Tone::Bad, l.to_string());
                }
                if lines.len() > MAX_LISTED {
                    a.effect(1, Tone::Muted, trf!("… and {} more", "… y {} más", fmt_count((lines.len() - MAX_LISTED) as u64)));
                }
                if lines.len() > 100 {
                    a.raise(Risk::Critical);
                }
            }
        }
        None => {
            a.effect(1, Tone::Muted, tr!(
                "The simulation took too long (huge tree); the result is unknown.",
                "La simulación tardaba demasiado (árbol enorme); el resultado es desconocido."
            ));
        }
    }
    a.tip(tr!(
        "Run the same find without -delete / -exec first to review the list.",
        "Ejecuta antes el mismo find sin -delete / -exec para revisar la lista."
    ));
    Verdict::Risky(a)
}
