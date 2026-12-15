//! File analyzers: permissions (chmod/chown/chgrp/setfacl/chattr), overwrite
//! (mv/cp/truncate/ln/rsync) and editing of critical configuration
//! (editors, sed -i, tee).

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::delete::describe_meta;
use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::args;
use crate::util::{self, fmt_count, human_size, mode_string};
use crate::{tr, trf};

const MAX_LISTED: usize = 6;

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

/// Applies a chmod mode (octal or symbolic) to an existing mode.
/// Returns `None` when the expression cannot be understood.
pub fn apply_chmod(expr: &str, old: u32, is_dir: bool) -> Option<u32> {
    if !expr.is_empty() && expr.chars().all(|c| c.is_digit(8)) {
        let v = u32::from_str_radix(expr, 8).ok()?;
        // Directories keep setuid/setgid unless 5+ digits are given (GNU behaviour).
        if is_dir && expr.len() <= 4 {
            return Some((old & 0o6000 & if expr.len() == 4 { 0 } else { 0o7777 }) | v);
        }
        return Some(v);
    }
    let mut mode = old & 0o7777;
    for clause in expr.split(',') {
        let bytes: Vec<char> = clause.chars().collect();
        let mut i = 0;
        let mut who = 0u32;
        while i < bytes.len() && "ugoa".contains(bytes[i]) {
            who |= match bytes[i] {
                'u' => 0o4700,
                'g' => 0o2070,
                'o' => 0o1007,
                _ => 0o7777,
            };
            i += 1;
        }
        let who_given = who != 0;
        if !who_given {
            // a, filtered by umask (assume 022)
            who = 0o7777;
        }
        if i >= bytes.len() {
            return None;
        }
        while i < bytes.len() {
            let op = bytes[i];
            if !"+-=".contains(op) {
                return None;
            }
            i += 1;
            let mut perm = 0u32;
            while i < bytes.len() && "rwxXstugo".contains(bytes[i]) {
                perm |= match bytes[i] {
                    'r' => 0o444,
                    'w' => 0o222,
                    'x' => 0o111,
                    'X' => {
                        if is_dir || old & 0o111 != 0 {
                            0o111
                        } else {
                            0
                        }
                    }
                    's' => 0o6000,
                    't' => 0o1000,
                    'u' => {
                        let u = (old >> 6) & 7;
                        u | u << 3 | u << 6
                    }
                    'g' => {
                        let g = (old >> 3) & 7;
                        g | g << 3 | g << 6
                    }
                    'o' => {
                        let o = old & 7;
                        o | o << 3 | o << 6
                    }
                    _ => 0,
                };
                i += 1;
            }
            let mut mask = who & perm;
            if !who_given {
                mask &= !0o022;
                if op == '-' {
                    mask = who & perm & !0o022;
                }
            }
            match op {
                '+' => mode |= mask,
                '-' => mode &= !mask,
                _ => {
                    let clear = if who_given { who & 0o777 | (who & 0o6000) } else { 0o777 };
                    mode = (mode & !clear) | mask;
                }
            }
        }
    }
    Some(mode)
}

fn describe_mode_change(old: u32, new: u32) -> Vec<(Tone, String)> {
    let mut out = Vec::new();
    let added = new & !old;
    let removed = old & !new;
    if added & 0o002 != 0 {
        out.push((Tone::Bad, tr!("ANY user of the system will be able to modify it", "CUALQUIER usuario del sistema podrá modificarlo").to_string()));
    }
    if added & 0o004 != 0 {
        out.push((Tone::Warn, tr!("any user will be able to read it", "cualquier usuario podrá leerlo").to_string()));
    }
    if added & 0o4000 != 0 {
        out.push((Tone::Bad, tr!("setuid: it will run with the privileges of its owner", "setuid: se ejecutará con los privilegios de su propietario").to_string()));
    }
    if added & 0o2000 != 0 {
        out.push((Tone::Warn, tr!("setgid bit added", "se añade el bit setgid").to_string()));
    }
    if removed & 0o400 != 0 || removed & 0o200 != 0 {
        out.push((Tone::Bad, tr!("the OWNER loses read/write access", "el PROPIETARIO pierde el acceso de lectura/escritura").to_string()));
    }
    if removed & 0o111 != 0 {
        out.push((Tone::Warn, tr!("execute/traverse permission is removed", "se quita el permiso de ejecución/acceso").to_string()));
    }
    out
}

pub fn permissions(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "chmod" => chmod(ctx),
        "chown" | "chgrp" => chown(ctx),
        "setfacl" => setfacl(ctx),
        "chattr" => chattr(ctx),
        _ => Verdict::Unknown,
    }
}

fn recursive_count(path: &Path) -> (u64, bool) {
    let st = util::walk_stats(path, 200_000, 800);
    (st.entries(), st.truncated)
}

fn chmod(ctx: &Ctx) -> Verdict {
    // A mode like "-x" or "-w" starts with '-' and is not an option: handle it.
    let mut a_args = Vec::new();
    let mut mode: Option<String> = None;
    let mut recursive = false;
    let mut reference: Option<String> = None;
    for a in &ctx.args {
        if a == "-R" || a == "--recursive" {
            recursive = true;
        } else if let Some(r) = a.strip_prefix("--reference=") {
            reference = Some(r.to_string());
        } else if a.starts_with("--") || matches!(a.as_str(), "-v" | "-c" | "-f" | "-h") {
        } else if mode.is_none() && reference.is_none() {
            mode = Some(a.clone());
        } else {
            a_args.push(a.clone());
        }
    }
    let Some(mode_expr) = mode.or(reference.clone().map(|r| format!("={}", r))) else { return Verdict::Safe };
    if a_args.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("permissions", Risk::Low, trf!(
        "Change permissions to \"{}\" on {}{}",
        "Cambiar los permisos a \"{}\" en {}{}",
        mode_expr,
        a_args.join(", "),
        if recursive { tr!(" (recursively)", " (de forma recursiva)") } else { "" }
    ));
    for (i, f) in a_args.iter().enumerate() {
        let abs = util::real_parent_path(f);
        let Ok(m) = std::fs::metadata(f) else {
            if i < MAX_LISTED {
                a.effect(1, Tone::Muted, trf!("{}: does not exist", "{}: no existe", f));
            }
            continue;
        };
        let old = m.mode() & 0o7777;
        let new = if reference.is_some() {
            std::fs::metadata(reference.as_ref().unwrap()).map(|r| r.mode() & 0o7777).ok()
        } else {
            apply_chmod(&mode_expr, old, m.is_dir())
        };
        if i < MAX_LISTED {
            match new {
                Some(n) => {
                    let ft = m.mode() & libc::S_IFMT;
                    a.effect(1, Tone::Normal, format!("{}  {} ({:o}) → {} ({:o})", f, mode_string(ft | old), old, mode_string(ft | n), n));
                    for (tone, msg) in describe_mode_change(old, n) {
                        if tone == Tone::Bad {
                            a.raise(Risk::Medium);
                        }
                        a.effect(2, tone, msg);
                    }
                }
                None => {
                    a.effect(1, Tone::Normal, format!("{}  {}", f, mode_string(m.mode())));
                }
            }
        }
        if ctx.cfg.is_protected(&abs) {
            a.raise(if recursive { Risk::Critical } else { Risk::High });
            a.warn(trf!(
                "{} is a protected system path: wrong permissions can break sudo, SSH (it refuses insecure keys) or the whole system.",
                "{} es una ruta protegida del sistema: unos permisos incorrectos pueden romper sudo, SSH (rechaza claves inseguras) o todo el sistema.",
                abs.display()
            ));
        } else if ctx.cfg.is_critical_config(&abs) || abs.to_string_lossy().contains("/.ssh") {
            a.raise(Risk::Medium);
        }
        if recursive && m.is_dir() {
            a.raise(Risk::Medium);
            let (n, trunc) = recursive_count(&abs);
            a.effect(2, Tone::Warn, trf!(
                "{}{} files and folders inside will change too",
                "{}{} ficheros y carpetas de dentro también cambiarán",
                if trunc { tr!("more than ", "más de ") } else { "" },
                fmt_count(n)
            ));
            if mode_expr.chars().all(|c| c.is_ascii_digit()) {
                a.tip(tr!(
                    "A numeric mode with -R gives files and directories the same bits (e.g. 644 makes directories untraversable; 755/777 makes every file executable). Consider u=rwX,go=rX.",
                    "Un modo numérico con -R aplica los mismos bits a ficheros y directorios (p. ej. 644 deja los directorios inaccesibles; 755/777 hace ejecutables todos los ficheros). Considera u=rwX,go=rX."
                ));
            }
        }
    }
    if mode_expr.contains("777") || mode_expr.contains("o+w") || mode_expr.contains("a+w") {
        a.raise(Risk::High);
        a.warn(tr!("Making files world-writable is a serious security risk.", "Dar permiso de escritura a todo el mundo es un riesgo de seguridad grave."));
    }
    Verdict::Risky(a)
}

fn chown(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "", &[]);
    let recursive = p.has('R', "recursive");
    let has_ref = p.longs.iter().any(|l| l.starts_with("reference"));
    let mut ops = p.operands.clone();
    if ops.is_empty() || (!has_ref && ops.len() < 2) {
        return Verdict::Safe;
    }
    let spec = if has_ref { p.value("", "--reference").unwrap_or("").to_string() } else { ops.remove(0) };
    let (owner, group) = if ctx.name == "chgrp" {
        (None, Some(spec.clone()))
    } else {
        match spec.split_once(':').or_else(|| spec.split_once('.')) {
            Some((u, g)) => (if u.is_empty() { None } else { Some(u.to_string()) }, if g.is_empty() { None } else { Some(g.to_string()) }),
            None => (Some(spec.clone()), None),
        }
    };
    let mut a = Analysis::new("permissions", Risk::Low, trf!(
        "Change the owner of {} to {}{}",
        "Cambiar el propietario de {} a {}{}",
        ops.join(", "),
        spec,
        if recursive { tr!(" (recursively)", " (de forma recursiva)") } else { "" }
    ));
    if let Some(u) = &owner {
        if !has_ref && !u.chars().all(|c| c.is_ascii_digit()) && util::user_by_name(u).is_none() {
            a.warn(trf!("The user \"{}\" does not exist: chown will fail.", "El usuario \"{}\" no existe: chown fallará.", u));
        }
    }
    if let Some(g) = &group {
        if !has_ref && !util::group_exists(g) {
            a.warn(trf!("The group \"{}\" does not exist: the command will fail.", "El grupo \"{}\" no existe: el comando fallará.", g));
        }
    }
    for (i, f) in ops.iter().enumerate() {
        let abs = util::real_parent_path(f);
        let Ok(m) = std::fs::symlink_metadata(f) else { continue };
        if i < MAX_LISTED {
            a.effect(1, Tone::Normal, trf!(
                "{}: now {}:{}",
                "{}: ahora {}:{}",
                f,
                util::user_name(m.uid()),
                util::group_name(m.gid())
            ));
        }
        if ctx.cfg.is_protected(&abs) || ctx.cfg.is_critical_config(&abs) {
            a.raise(if recursive || ctx.cfg.is_protected(&abs) { Risk::Critical } else { Risk::High });
            a.warn(trf!(
                "{} belongs to the system: changing its owner can break sudo, services or package upgrades.",
                "{} pertenece al sistema: cambiar su propietario puede romper sudo, servicios o actualizaciones de paquetes.",
                abs.display()
            ));
        }
        if recursive && m.is_dir() {
            a.raise(Risk::Medium);
            let (n, trunc) = recursive_count(&abs);
            a.effect(2, Tone::Warn, trf!(
                "{}{} files and folders inside will change owner too",
                "{}{} ficheros y carpetas de dentro también cambiarán de propietario",
                if trunc { tr!("more than ", "más de ") } else { "" },
                fmt_count(n)
            ));
        }
    }
    Verdict::Risky(a)
}

fn setfacl(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "mMxX", &["modify", "modify-file", "remove", "remove-file", "set", "set-file"]);
    let changes = p.has('b', "remove-all") || p.has('k', "remove-default") || !p.values.is_empty() || p.has_long_prefix("set");
    if !changes || p.operands.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("permissions", Risk::Low, trf!("Change the ACLs of {}", "Cambiar las ACL de {}", p.operands.join(", ")));
    if p.has('b', "remove-all") {
        a.effect(1, Tone::Bad, tr!("ALL extended ACL entries are removed", "se eliminan TODAS las entradas ACL extendidas"));
    }
    for (k, v) in &p.values {
        a.effect(1, Tone::Warn, format!("{} {}", k, v));
    }
    if p.has('R', "recursive") {
        a.raise(Risk::Medium);
    }
    for f in &p.operands {
        if ctx.cfg.is_protected(&util::abs_path(f)) {
            a.raise(Risk::High);
        }
    }
    Verdict::Risky(a)
}

fn chattr(ctx: &Ctx) -> Verdict {
    let attrs: Vec<&String> = ctx.args.iter().filter(|a| (a.starts_with('+') || a.starts_with('-') || a.starts_with('=')) && a.len() > 1 && !a.starts_with("-R") && !a.starts_with("-V") && !a.starts_with("-f")).collect();
    let files: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('+') && !a.starts_with('-') && !a.starts_with('=')).collect();
    if attrs.is_empty() || files.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("permissions", Risk::Low, trf!("Change file attributes {} on {}", "Cambiar los atributos {} en {}", attrs.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "), files.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    for at in &attrs {
        if at.contains('i') {
            let on = at.starts_with('+') || at.starts_with('=');
            a.raise(Risk::Medium);
            a.effect(1, Tone::Warn, if on {
                tr!("+i (immutable): nobody, not even root, can modify or delete it until removed; package upgrades touching it will fail", "+i (inmutable): nadie, ni siquiera root, podrá modificarlo ni borrarlo hasta quitarlo; las actualizaciones que lo toquen fallarán")
            } else {
                tr!("-i: the file becomes modifiable/deletable again", "-i: el fichero vuelve a poder modificarse/borrarse")
            });
        }
        if at.contains('a') {
            a.effect(1, Tone::Warn, tr!("a (append-only): it can only be appended to", "a (solo añadir): solo se podrá añadir contenido"));
        }
    }
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// Overwrite / move
// ---------------------------------------------------------------------------

pub fn overwrite(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "mv" | "cp" => mv_cp(ctx),
        "truncate" => truncate(ctx),
        "ln" => ln(ctx),
        "rsync" => rsync(ctx),
        _ => Verdict::Unknown,
    }
}

fn mv_cp(ctx: &Ctx) -> Verdict {
    let is_mv = ctx.name == "mv";
    let p = args::parse(&ctx.args, "tSZ", &["target-directory", "suffix", "backup", "context", "sparse", "reflink", "preserve", "no-preserve", "update"]);
    if p.has_long("help") || p.has_long("version") {
        return Verdict::Safe;
    }
    let no_clobber = p.has('n', "no-clobber") || p.value("", "--update").map(|v| v == "none").unwrap_or(false);
    let backup = p.has('b', "") || p.has_long("backup") || p.has_long_prefix("backup");
    let interactive = p.has('i', "interactive");
    let recursive = p.has('r', "recursive") || p.has('R', "") || p.has('a', "archive");
    let no_target_dir = p.has('T', "no-target-directory");
    let mut ops = p.operands.clone();
    let target_dir = p.value("-t", "--target-directory").map(|s| s.to_string());
    let (sources, dest): (Vec<String>, String) = match target_dir {
        Some(t) => (ops.clone(), t),
        None => {
            if ops.len() < 2 {
                return Verdict::Safe;
            }
            let d = ops.pop().unwrap();
            (ops, d)
        }
    };
    let dest_abs = util::real_parent_path(&dest);
    let dest_is_dir = !no_target_dir && std::fs::metadata(&dest).map(|m| m.is_dir()).unwrap_or(false);

    // Destination paths that would be replaced.
    let mut overwritten: Vec<(String, PathBuf, std::fs::Metadata)> = Vec::new();
    let mut moved_critical: Vec<PathBuf> = Vec::new();
    for s in &sources {
        let s_abs = util::real_parent_path(s);
        if is_mv && (ctx.cfg.is_protected(&s_abs) || ctx.cfg.is_critical_config(&s_abs)) {
            moved_critical.push(s_abs.clone());
        }
        let name = Path::new(s.trim_end_matches('/')).file_name().map(|n| n.to_os_string());
        let target = if dest_is_dir {
            match name {
                Some(n) => dest_abs.join(n),
                None => continue,
            }
        } else {
            dest_abs.clone()
        };
        if target == s_abs {
            continue;
        }
        if let Ok(m) = std::fs::symlink_metadata(&target) {
            if !(m.is_dir() && std::fs::metadata(s).map(|x| x.is_dir()).unwrap_or(false) && !is_mv) {
                overwritten.push((target.display().to_string(), target, m));
            }
        }
    }
    let protected_dest = ctx.cfg.is_protected(&dest_abs) && !dest_is_dir;
    let critical_dest = overwritten.iter().any(|(_, p, _)| ctx.cfg.is_critical_config(p) || ctx.cfg.is_protected(p));

    if overwritten.is_empty() && moved_critical.is_empty() && !protected_dest && !(critical_dest) {
        // Nothing gets replaced and no system path is moved: not critical.
        if !(is_mv && ctx.cfg.is_critical_config(&dest_abs)) {
            return Verdict::Safe;
        }
    }
    if no_clobber && moved_critical.is_empty() {
        return Verdict::Safe;
    }

    let verb = if is_mv { tr!("Move", "Mover") } else { tr!("Copy", "Copiar") };
    let mut a = Analysis::new("overwrite", Risk::Medium, trf!(
        "{} {} → {}",
        "{} {} → {}",
        verb,
        if sources.len() == 1 { sources[0].clone() } else { trf!("{} items", "{} elementos", sources.len()) },
        dest
    ));
    if !overwritten.is_empty() {
        a.summary(if is_mv {
            tr!("mv silently REPLACES existing files at the destination: their previous content is lost.", "mv SUSTITUYE en silencio los ficheros existentes en el destino: su contenido anterior se pierde.")
        } else {
            tr!("cp silently OVERWRITES existing files at the destination: their previous content is lost.", "cp SOBRESCRIBE en silencio los ficheros existentes en el destino: su contenido anterior se pierde.")
        });
    }
    for (shown, (disp, path, m)) in overwritten.iter().enumerate() {
        if shown >= MAX_LISTED {
            a.effect(1, Tone::Muted, trf!("… and {} more", "… y {} más", overwritten.len() - MAX_LISTED));
            break;
        }
        a.effect(1, Tone::Bad, trf!("{} will be REPLACED", "{} será SUSTITUIDO", disp));
        a.effect(2, Tone::Muted, trf!("current: {}", "actual: {}", describe_meta(path, m)));
        if m.is_dir() && is_mv {
            a.effect(2, Tone::Muted, tr!("(mv only replaces an EMPTY directory; otherwise it fails)", "(mv solo sustituye un directorio VACÍO; si no, falla)"));
        }
    }
    if recursive && !is_mv && dest_is_dir {
        a.effect(1, Tone::Warn, tr!("files with the same name inside the destination tree are overwritten too", "también se sobrescriben los ficheros con el mismo nombre dentro del árbol de destino"));
    }
    if overwritten.len() > 5 {
        a.raise(Risk::High);
    }
    if critical_dest {
        a.raise(Risk::High);
        a.warn(tr!(
            "A critical configuration file will be replaced. A wrong file can stop services or prevent login / boot.",
            "Se sustituirá un fichero de configuración crítico. Un fichero erróneo puede parar servicios o impedir el acceso / arranque."
        ));
    }
    for m in &moved_critical {
        a.raise(if ctx.cfg.is_protected(m) { Risk::Critical } else { Risk::High });
        a.warn(trf!(
            "{} is a system path: moving it makes it disappear from its expected location.",
            "{} es una ruta del sistema: moverla hace que desaparezca de su ubicación esperada.",
            m.display()
        ));
    }
    if protected_dest {
        a.raise(Risk::Critical);
    }
    if backup {
        a.risk = a.risk.min(Risk::Low);
        a.effect(1, Tone::Good, tr!("--backup: the replaced files are kept with a ~ suffix", "--backup: los ficheros sustituidos se conservan con el sufijo ~"));
    } else if !overwritten.is_empty() {
        a.tip(trf!(
            "Use `{} -b` (backup) or `{} -i` (ask per file) to keep the previous versions.",
            "Usa `{} -b` (copia de seguridad) o `{} -i` (preguntar por fichero) para conservar las versiones anteriores.",
            ctx.name,
            ctx.name
        ));
    }
    if interactive {
        a.summary(tr!("-i: it will also ask before each overwrite.", "-i: además preguntará antes de cada sobrescritura."));
    }
    Verdict::Risky(a)
}

fn truncate(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "sor", &["size", "reference", "io-blocks"]);
    let size = p.value("-s", "--size").unwrap_or("").to_string();
    if p.operands.is_empty() {
        return Verdict::Safe;
    }
    let existing: Vec<(String, std::fs::Metadata)> = p.operands.iter().filter_map(|f| std::fs::metadata(f).ok().map(|m| (f.clone(), m))).collect();
    if existing.is_empty() || size.starts_with('+') {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("overwrite", Risk::Medium, trf!("Truncate {} to size {}", "Truncar {} al tamaño {}", p.operands.join(", "), size));
    for (f, m) in existing.iter().take(MAX_LISTED) {
        a.effect(1, Tone::Bad, trf!(
            "{} ({}): content beyond {} is lost",
            "{} ({}): se pierde el contenido más allá de {}",
            f,
            human_size(m.len()),
            if size.is_empty() { "?" } else { &size }
        ));
        if ctx.cfg.is_critical_config(&util::abs_path(f)) {
            a.raise(Risk::High);
        }
    }
    if size == "0" {
        a.action = trf!("Empty the content of {}", "Vaciar el contenido de {}", p.operands.join(", "));
        if ctx.cfg.trash.enabled {
            // An empty copy can't be "trashed", but we keep the old content.
        }
    }
    Verdict::Risky(a)
}

fn ln(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "tS", &["target-directory", "suffix", "backup"]);
    let force = p.has('f', "force");
    if !force || p.operands.len() < 2 {
        return Verdict::Safe;
    }
    let dest = p.operands.last().unwrap().clone();
    let dest_abs = util::real_parent_path(&dest);
    let Ok(m) = std::fs::symlink_metadata(&dest) else { return Verdict::Safe };
    if m.is_dir() && !p.has('n', "no-dereference") && !p.has('T', "no-target-directory") {
        return Verdict::Safe; // creates the link inside the directory
    }
    let mut a = Analysis::new("overwrite", Risk::Medium, trf!("Replace {} with a link to {}", "Sustituir {} por un enlace a {}", dest, p.operands[0]));
    a.effect(1, Tone::Bad, trf!("current {}: {}", "{} actual: {}", dest, describe_meta(&dest_abs, &m)));
    a.effect(2, Tone::Bad, tr!("it will be replaced by the link (-f)", "será sustituido por el enlace (-f)"));
    if ctx.cfg.is_critical_config(&dest_abs) || ctx.cfg.is_protected(&dest_abs) {
        a.raise(Risk::High);
    }
    Verdict::Risky(a)
}

fn rsync(ctx: &Ctx) -> Verdict {
    let del: Vec<&String> = ctx.args.iter().filter(|a| a.starts_with("--delete") || *a == "--remove-source-files").collect();
    let dry = ctx.args.iter().any(|a| a == "-n" || a == "--dry-run" || (a.starts_with('-') && !a.starts_with("--") && a.contains('n')));
    if del.is_empty() || dry {
        return Verdict::Safe;
    }
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    let dest = ops.last().map(|s| s.as_str()).unwrap_or("?");
    let mut a = Analysis::new("overwrite", Risk::High, trf!("Synchronise into {} deleting extra files", "Sincronizar en {} borrando los ficheros sobrantes", dest));
    for d in &del {
        if d.starts_with("--delete") {
            a.effect(1, Tone::Bad, trf!("{}: files in {} that do not exist in the source are DELETED", "{}: los ficheros de {} que no existan en el origen se BORRAN", d, dest));
        } else {
            a.effect(1, Tone::Bad, tr!("--remove-source-files: source files are deleted after transfer", "--remove-source-files: los ficheros de origen se borran tras la transferencia"));
        }
    }
    if ops.iter().any(|o| o.is_empty() || o.as_str() == "/") {
        a.raise(Risk::Critical);
    }
    a.tip(tr!("Run it first with --dry-run (-n) to see what would be deleted.", "Ejecútalo antes con --dry-run (-n) para ver qué se borraría."));
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// Critical configuration editing
// ---------------------------------------------------------------------------

pub fn config_edit(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "sed" => sed(ctx),
        "tee" => tee(ctx),
        _ => editor(ctx),
    }
}

fn critical_files<'b>(ctx: &Ctx, files: impl Iterator<Item = &'b String>) -> Vec<(String, PathBuf)> {
    files
        .filter(|f| !f.starts_with('-') && !f.starts_with('+'))
        .map(|f| (f.clone(), util::real_parent_path(f)))
        .filter(|(_, p)| ctx.cfg.is_critical_config(p))
        .collect()
}

fn config_hints(a: &mut Analysis, ctx: &Ctx, path: &Path) {
    let s = path.to_string_lossy();
    let hint = if s.starts_with("/etc/sudoers") {
        Some(tr!("A syntax error in sudoers disables sudo for everybody. Use `visudo` (it validates before saving).", "Un error de sintaxis en sudoers desactiva sudo para todos. Usa `visudo` (valida antes de guardar)."))
    } else if s.starts_with("/etc/ssh/sshd_config") {
        Some(tr!("Validate with `sudo sshd -t` before restarting SSH, or you may lose remote access.", "Valida con `sudo sshd -t` antes de reiniciar SSH, o podrías perder el acceso remoto."))
    } else if s == "/etc/fstab" {
        Some(tr!("An invalid /etc/fstab can stop the boot. Test it with `sudo mount -a` / `findmnt --verify`.", "Un /etc/fstab inválido puede impedir el arranque. Pruébalo con `sudo mount -a` / `findmnt --verify`."))
    } else if s.starts_with("/etc/netplan") {
        Some(tr!("Apply network changes with `sudo netplan try` (automatic rollback).", "Aplica cambios de red con `sudo netplan try` (vuelta atrás automática)."))
    } else if s == "/etc/passwd" || s == "/etc/shadow" || s == "/etc/group" || s == "/etc/gshadow" {
        Some(tr!("Use vipw / vigr to edit account files safely (locking + validation).", "Usa vipw / vigr para editar los ficheros de cuentas de forma segura (bloqueo + validación)."))
    } else if s.starts_with("/etc/default/grub") || s.starts_with("/boot") {
        Some(tr!("Boot configuration: a mistake can leave the server unable to start.", "Configuración de arranque: un error puede dejar el servidor sin arrancar."))
    } else {
        None
    };
    if let Some(h) = hint {
        if s.starts_with("/etc/sudoers") || s == "/etc/fstab" || s.starts_with("/boot") || s == "/etc/shadow" || s == "/etc/passwd" {
            a.raise(Risk::High);
        }
        a.tip(h);
    }
    if !ctx.as_root && !util::access_ok(path, libc::W_OK) && path.exists() {
        a.tip(tr!("You have no write permission: you will not be able to save it without sudo.", "No tienes permiso de escritura: no podrás guardarlo sin sudo."));
    }
}

fn backup_tip(a: &mut Analysis, f: &str) {
    a.tip(trf!(
        "Make a backup first: sudo cp -a {} {}.bak",
        "Haz antes una copia: sudo cp -a {} {}.bak",
        util::shell_quote(f),
        util::shell_quote(f)
    ));
}

fn editor(ctx: &Ctx) -> Verdict {
    let files = critical_files(ctx, ctx.args.iter());
    if files.is_empty() {
        return Verdict::Safe;
    }
    let names: Vec<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
    let mut a = Analysis::new("config", Risk::Medium, trf!("Edit critical configuration: {}", "Editar configuración crítica: {}", names.join(", ")));
    a.summary(tr!(
        "Changes in these files affect system services. Many services only read them on restart, so a mistake may show up later (e.g. on the next reboot).",
        "Los cambios en estos ficheros afectan a servicios del sistema. Muchos servicios solo los leen al reiniciar, así que un error puede aparecer más tarde (p. ej. en el próximo arranque)."
    ));
    for (f, p) in &files {
        match std::fs::metadata(p) {
            Ok(m) => {
                a.effect(1, Tone::Normal, format!("{}  — {}", f, describe_meta(p, &m)));
            }
            Err(_) => {
                a.effect(1, Tone::Warn, trf!("{} (new file)", "{} (fichero nuevo)", f));
            }
        }
        config_hints(&mut a, ctx, p);
    }
    backup_tip(&mut a, &files[0].0);
    Verdict::Risky(a)
}

fn sed(ctx: &Ctx) -> Verdict {
    let in_place = ctx.args.iter().any(|a| a == "-i" || a.starts_with("-i") || a.starts_with("--in-place") || (a.starts_with('-') && !a.starts_with("--") && a.contains('i')));
    if !in_place {
        return Verdict::Safe;
    }
    // Skip the script (first operand unless -e/-f was given).
    let has_script_opt = ctx.args.iter().any(|a| a == "-e" || a == "-f" || a.starts_with("--expression") || a.starts_with("--file"));
    let mut ops = Vec::new();
    let mut skip_next = false;
    let mut script: Option<String> = None;
    for a in &ctx.args {
        if skip_next {
            if script.is_none() {
                script = Some(a.clone());
            }
            skip_next = false;
            continue;
        }
        if a == "-e" || a == "-f" || a == "--expression" || a == "--file" {
            skip_next = true;
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        ops.push(a.clone());
    }
    if !has_script_opt && !ops.is_empty() {
        script = Some(ops.remove(0));
    }
    let backup_suffix = ctx.args.iter().find_map(|a| a.strip_prefix("-i").filter(|s| !s.is_empty()).or_else(|| a.strip_prefix("--in-place=")));
    let files = critical_files(ctx, ops.iter());
    let all_files: Vec<&String> = ops.iter().collect();
    if all_files.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("config", if files.is_empty() { Risk::Low } else { Risk::Medium }, trf!(
        "Modify in place: {}",
        "Modificar directamente: {}",
        all_files.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
    ));
    a.summary(tr!(
        "sed -i rewrites the files directly; there is no undo unless a backup suffix is used (-i.bak).",
        "sed -i reescribe los ficheros directamente; no hay forma de deshacer salvo que se use un sufijo de copia (-i.bak)."
    ));
    if let Some(s) = &script {
        a.effect(1, Tone::Normal, trf!("expression: {}", "expresión: {}", s));
        // Preview: run the same expression without -i and count changed lines.
        if !has_script_opt && !s.contains('w') && !s.contains('e') {
            for f in all_files.iter().take(3) {
                if let Ok(orig) = std::fs::read_to_string(f) {
                    if orig.len() > 4 * 1024 * 1024 {
                        continue;
                    }
                    let extended = ctx.args.iter().any(|a| a == "-E" || a == "-r" || a == "--regexp-extended");
                    let mut sargs: Vec<&str> = Vec::new();
                    if extended {
                        sargs.push("-E");
                    }
                    sargs.push("-e");
                    sargs.push(s);
                    sargs.push("--");
                    sargs.push(f);
                    if let Some(out) = util::run_cmd("sed", &sargs, 2000) {
                        if out.code == 0 {
                            let changed = diff_count(&orig, &out.stdout);
                            if changed == 0 {
                                a.effect(2, Tone::Good, trf!("{}: no line would change", "{}: no cambiaría ninguna línea", f));
                            } else {
                                a.effect(2, Tone::Bad, trf!("{}: {} lines would change", "{}: cambiarían {} líneas", f, changed));
                                for (old, new) in diff_examples(&orig, &out.stdout, 2) {
                                    a.effect(3, Tone::Muted, format!("- {}", crate::ui::truncate(&old, 70)));
                                    a.effect(3, Tone::Muted, format!("+ {}", crate::ui::truncate(&new, 70)));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for (_, p) in &files {
        config_hints(&mut a, ctx, p);
    }
    if backup_suffix.is_some() {
        a.risk = Risk::Low;
        a.effect(1, Tone::Good, tr!("a backup copy of each file will be kept", "se conservará una copia de seguridad de cada fichero"));
    } else if let Some((f, _)) = files.first() {
        backup_tip(&mut a, f);
    }
    if files.is_empty() {
        return Verdict::Safe;
    }
    Verdict::Risky(a)
}

fn diff_count(a: &str, b: &str) -> usize {
    let la: Vec<&str> = a.lines().collect();
    let lb: Vec<&str> = b.lines().collect();
    let common = la.iter().zip(lb.iter()).filter(|(x, y)| x != y).count();
    common + la.len().abs_diff(lb.len())
}

fn diff_examples(a: &str, b: &str, n: usize) -> Vec<(String, String)> {
    a.lines().zip(b.lines()).filter(|(x, y)| x != y).take(n).map(|(x, y)| (x.to_string(), y.to_string())).collect()
}

fn tee(ctx: &Ctx) -> Verdict {
    let append = ctx.args.iter().any(|a| a == "-a" || a == "--append");
    let files = critical_files(ctx, ctx.args.iter());
    if files.is_empty() {
        return Verdict::Safe;
    }
    let names: Vec<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
    let mut a = Analysis::new("config", if append { Risk::Low } else { Risk::Medium }, if append {
        trf!("Append to critical configuration: {}", "Añadir a configuración crítica: {}", names.join(", "))
    } else {
        trf!("OVERWRITE critical configuration: {}", "SOBRESCRIBIR configuración crítica: {}", names.join(", "))
    });
    for (f, p) in &files {
        if let Ok(m) = std::fs::metadata(p) {
            a.effect(1, if append { Tone::Warn } else { Tone::Bad }, format!("{}  — {}", f, describe_meta(p, &m)));
            if !append {
                a.raise(Risk::High);
                a.effect(2, Tone::Bad, tr!("its current content is replaced by the input of tee", "su contenido actual se sustituye por la entrada de tee"));
            }
        }
        config_hints(&mut a, ctx, p);
    }
    if !append {
        backup_tip(&mut a, &files[0].0);
    }
    Verdict::Risky(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chmod_math() {
        assert_eq!(apply_chmod("755", 0o644, false), Some(0o755));
        assert_eq!(apply_chmod("u+x", 0o644, false), Some(0o744));
        assert_eq!(apply_chmod("go-r", 0o644, false), Some(0o600));
        assert_eq!(apply_chmod("a+w", 0o644, false), Some(0o666));
        assert_eq!(apply_chmod("o=", 0o777, false), Some(0o770));
        assert_eq!(apply_chmod("+x", 0o644, false), Some(0o755));
        assert_eq!(apply_chmod("u+s", 0o755, false), Some(0o4755));
        assert_eq!(apply_chmod("bogus", 0o644, false), None);
    }
}
