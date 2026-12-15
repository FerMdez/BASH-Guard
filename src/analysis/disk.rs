//! Disk & filesystem analyzer: mkfs*, partitioning tools, wipefs, dd, mount,
//! umount, swapoff, LVM, mdadm, ZFS, cryptsetup, blkdiscard, resize2fs.

use std::os::unix::fs::FileTypeExt;
use std::path::Path;

use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::util::{self, human_size};
use crate::{tr, trf};

pub fn analyze(ctx: &Ctx) -> Verdict {
    let n = ctx.name.as_str();
    if n.starts_with("mkfs") || n == "mke2fs" || n == "mkswap" {
        return mkfs(ctx);
    }
    match n {
        "fdisk" | "sfdisk" | "cfdisk" | "gdisk" | "sgdisk" | "parted" => partition(ctx),
        "wipefs" => wipefs(ctx),
        "dd" => dd(ctx),
        "mount" => mount(ctx),
        "umount" => umount(ctx),
        "swapoff" => swapoff(ctx),
        "lvremove" | "vgremove" | "pvremove" | "lvreduce" | "lvresize" => lvm(ctx),
        "mdadm" => mdadm(ctx),
        "zpool" | "zfs" => zfs(ctx),
        "cryptsetup" => cryptsetup(ctx),
        "blkdiscard" => blkdiscard(ctx),
        "resize2fs" => resize(ctx),
        _ => Verdict::Unknown,
    }
}

/// Size of a block device in bytes (from sysfs).
fn block_size(dev: &Path) -> Option<u64> {
    let real = std::fs::canonicalize(dev).ok()?;
    let name = real.file_name()?.to_string_lossy().to_string();
    let candidates = [format!("/sys/class/block/{}/size", name)];
    for c in candidates {
        if let Ok(s) = std::fs::read_to_string(&c) {
            return s.trim().parse::<u64>().ok().map(|n| n * 512);
        }
    }
    None
}

fn block_model(dev: &Path) -> Option<String> {
    let real = std::fs::canonicalize(dev).ok()?;
    let name = real.file_name()?.to_string_lossy().to_string();
    std::fs::read_to_string(format!("/sys/class/block/{}/device/model", name)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Current filesystem signature (needs blkid; usually root only).
fn fs_signature(dev: &str) -> Option<String> {
    let out = util::run_cmd("blkid", &["-o", "export", dev], 3000)?;
    if out.code != 0 {
        return None;
    }
    let get = |k: &str| out.stdout.lines().find_map(|l| l.strip_prefix(&format!("{}=", k))).map(|s| s.to_string());
    let mut parts = Vec::new();
    if let Some(t) = get("TYPE") {
        parts.push(t);
    }
    if let Some(l) = get("LABEL") {
        parts.push(format!("label \"{}\"", l));
    }
    if let Some(u) = get("UUID") {
        parts.push(format!("UUID {}", u));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

/// Describes a block device target and raises risks according to its state.
fn describe_device(a: &mut Analysis, ctx: &Ctx, dev: &str) {
    let p = Path::new(dev);
    let meta = std::fs::metadata(p);
    match meta {
        Ok(m) if m.file_type().is_block_device() => {
            let mut desc = dev.to_string();
            if let Some(sz) = block_size(p) {
                desc.push_str(&format!(" · {}", human_size(sz)));
            }
            if let Some(model) = block_model(p) {
                desc.push_str(&format!(" · {}", model));
            }
            a.effect(1, Tone::Normal, desc);
            if let Some(sig) = fs_signature(dev) {
                a.effect(2, Tone::Bad, trf!("current content: {} → will be destroyed", "contenido actual: {} → será destruido", sig));
            } else if !ctx.as_root {
                a.effect(2, Tone::Muted, tr!("(the current content can only be identified as root)", "(el contenido actual solo se puede identificar como root)"));
            }
            let mounts = util::mounts_of_device(p);
            for m in &mounts {
                a.raise(Risk::Critical);
                let critical = matches!(m.target.as_str(), "/" | "/boot" | "/boot/efi" | "/usr" | "/var" | "/home");
                a.warn(trf!(
                    "{} is MOUNTED on {} ({}){}. Its data is in use right now.",
                    "{} está MONTADO en {} ({}){}. Sus datos se están usando ahora mismo.",
                    m.source,
                    m.target,
                    m.fstype,
                    if critical { tr!(" — a SYSTEM filesystem", " — un sistema de ficheros del SISTEMA") } else { "" }
                ));
            }
            if let Ok(swaps) = std::fs::read_to_string("/proc/swaps") {
                let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                if swaps.lines().skip(1).any(|l| l.split_whitespace().next().map(|s| Path::new(s) == real).unwrap_or(false)) {
                    a.raise(Risk::Critical);
                    a.warn(trf!("{} is an ACTIVE swap device.", "{} es un dispositivo de swap ACTIVO.", dev));
                }
            }
        }
        Ok(m) if m.is_file() => {
            a.effect(1, Tone::Normal, trf!("{} (image file, {})", "{} (fichero imagen, {})", dev, human_size(m.len())));
        }
        Ok(_) => {
            a.effect(1, Tone::Normal, dev.to_string());
        }
        Err(_) => {
            a.effect(1, Tone::Muted, trf!("{}: does not exist", "{}: no existe", dev));
        }
    }
}

fn device_operands(args: &[String]) -> Vec<String> {
    args.iter().filter(|a| a.starts_with("/dev/") || (Path::new(a).exists() && !a.starts_with('-'))).cloned().collect()
}

fn mkfs(ctx: &Ctx) -> Verdict {
    if ctx.args.iter().any(|a| a == "-V" || a == "--version" || a == "-h" || a == "--help" || a == "-n") {
        return Verdict::Safe;
    }
    let devs = device_operands(&ctx.args);
    let Some(dev) = devs.last().cloned() else { return Verdict::Safe };
    let fstype = ctx.name.strip_prefix("mkfs.").map(|s| s.to_string()).or_else(|| {
        ctx.args.iter().position(|a| a == "-t").and_then(|i| ctx.args.get(i + 1)).cloned()
    });
    let mut a = Analysis::new("disk", Risk::Critical, if ctx.name == "mkswap" {
        trf!("Format {} as swap space", "Formatear {} como espacio de intercambio (swap)", dev)
    } else {
        trf!("FORMAT {} with a new {} filesystem", "FORMATEAR {} con un nuevo sistema de ficheros {}", dev, fstype.unwrap_or_else(|| "ext2".into()))
    });
    a.summary(tr!(
        "Creating a filesystem erases the existing one: every file on the device becomes inaccessible.",
        "Crear un sistema de ficheros borra el existente: todos los ficheros del dispositivo quedan inaccesibles."
    ));
    describe_device(&mut a, ctx, &dev);
    a.tip(tr!("Double-check the device name with `lsblk -f` before continuing.", "Comprueba el nombre del dispositivo con `lsblk -f` antes de continuar."));
    Verdict::Risky(a)
}

fn partition(ctx: &Ctx) -> Verdict {
    let ro = ctx.args.iter().any(|a| matches!(a.as_str(), "-l" | "--list" | "-s" | "--show-size" | "-p" | "--print" | "-v" | "--version" | "-h" | "--help" | "-d" | "--dump" | "-J" | "--json" | "-V" | "--verify" | "--list-free" | "-F" | "-i" | "--info"))
        || (ctx.name == "parted" && ctx.args.iter().any(|a| a == "print" || a == "-l"));
    if ro {
        return Verdict::Safe;
    }
    let devs = device_operands(&ctx.args);
    let mut a = Analysis::new("disk", Risk::High, trf!("Edit the partition table of {}", "Editar la tabla de particiones de {}", devs.first().cloned().unwrap_or_else(|| "?".into())));
    a.summary(tr!(
        "Deleting, moving or resizing partitions makes the data on them inaccessible. Changes are written when you confirm inside the tool (or immediately in scripted mode).",
        "Borrar, mover o redimensionar particiones deja sus datos inaccesibles. Los cambios se escriben al confirmar dentro de la herramienta (o de inmediato en modo script)."
    ));
    for d in devs.iter().take(2) {
        describe_device(&mut a, ctx, d);
    }
    if ctx.name == "sgdisk" && ctx.args.iter().any(|a| a.starts_with("-Z") || a.starts_with("--zap") || a == "-o" || a == "--clear") {
        a.raise(Risk::Critical);
        a.warn(tr!("--zap/--clear destroys the WHOLE partition table.", "--zap/--clear destruye TODA la tabla de particiones."));
    }
    if ctx.name == "sfdisk" || ctx.name == "parted" && ctx.args.iter().any(|a| a == "-s" || a == "--script") {
        a.raise(Risk::Critical);
    }
    a.tip(tr!("Back up the current table first: sfdisk -d /dev/sdX > table.bak", "Guarda antes la tabla actual: sfdisk -d /dev/sdX > tabla.bak"));
    Verdict::Risky(a)
}

fn wipefs(ctx: &Ctx) -> Verdict {
    let write = ctx.args.iter().any(|a| a == "-a" || a == "--all" || a.starts_with("-o") || a.starts_with("--offset") || a == "-af" || a == "-fa");
    if !write || ctx.args.iter().any(|a| a == "-n" || a == "--no-act") {
        return Verdict::Safe;
    }
    let devs = device_operands(&ctx.args);
    let mut a = Analysis::new("disk", Risk::Critical, trf!("Erase the filesystem / RAID / partition signatures of {}", "Borrar las firmas de sistema de ficheros / RAID / particiones de {}", devs.join(", ")));
    a.summary(tr!("Without signatures the system can no longer recognise or mount the content.", "Sin las firmas el sistema ya no podrá reconocer ni montar el contenido."));
    for d in devs.iter().take(4) {
        describe_device(&mut a, ctx, d);
    }
    a.tip(tr!("wipefs --backup saves the erased signatures so they can be restored with dd.", "wipefs --backup guarda las firmas borradas para poder restaurarlas con dd."));
    Verdict::Risky(a)
}

fn dd(ctx: &Ctx) -> Verdict {
    let of = ctx.args.iter().find_map(|a| a.strip_prefix("of=")).map(|s| s.to_string());
    let iff = ctx.args.iter().find_map(|a| a.strip_prefix("if=")).map(|s| s.to_string());
    let Some(of) = of else { return Verdict::Safe };
    if of == "/dev/null" {
        return Verdict::Safe;
    }
    let src = iff.unwrap_or_else(|| tr!("standard input", "la entrada estándar").into());
    let p = Path::new(&of);
    let is_block = std::fs::metadata(p).map(|m| m.file_type().is_block_device()).unwrap_or(false);
    let mut a = Analysis::new("disk", if is_block { Risk::Critical } else { Risk::Medium }, trf!("Write raw data from {} to {}", "Escribir datos en bruto de {} a {}", src, of));
    a.summary(tr!(
        "dd copies bytes blindly: there is no confirmation and no undo. A swapped if/of destroys the source.",
        "dd copia bytes a ciegas: no hay confirmación ni forma de deshacer. Intercambiar if/of destruye el origen."
    ));
    if is_block {
        a.effect(0, Tone::Bad, tr!("The target is a DEVICE: its current content will be overwritten", "El destino es un DISPOSITIVO: se sobrescribirá su contenido actual"));
        describe_device(&mut a, ctx, &of);
    } else if let Ok(m) = std::fs::metadata(p) {
        let notrunc = ctx.args.iter().any(|a| a.starts_with("conv=") && a.contains("notrunc"));
        a.effect(1, Tone::Bad, trf!(
            "{} ({}) will be {}",
            "{} ({}) será {}",
            of,
            human_size(m.len()),
            if notrunc { tr!("partially overwritten", "sobrescrito parcialmente") } else { tr!("truncated and overwritten", "truncado y sobrescrito") }
        ));
        if ctx.cfg.is_critical_config(&util::abs_path(&of)) {
            a.raise(Risk::High);
        }
    } else {
        return Verdict::Safe; // creates a new regular file
    }
    if matches!(src.as_str(), "/dev/zero" | "/dev/urandom" | "/dev/random") {
        a.effect(1, Tone::Bad, trf!("the data is replaced with {}: nothing can be recovered", "los datos se sustituyen por {}: no se podrá recuperar nada", src));
    }
    Verdict::Risky(a)
}

fn mount(ctx: &Ctx) -> Verdict {
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    let opts = ctx.args.iter().position(|a| a == "-o").and_then(|i| ctx.args.get(i + 1)).cloned().unwrap_or_default();
    if ops.is_empty() && !ctx.args.iter().any(|a| a == "-a" || a == "--all") {
        return Verdict::Safe; // just lists
    }
    let ops: Vec<&String> = ops.into_iter().filter(|o| **o != opts).collect();
    let remount = opts.split(',').any(|o| o == "remount");
    let mut a = Analysis::new("disk", Risk::Low, trf!("Mount: mount {}", "Montar: mount {}", ctx.args.join(" ")));
    if remount {
        a.raise(Risk::Medium);
        a.action = trf!("Remount {} with options {}", "Volver a montar {} con las opciones {}", ops.last().map(|s| s.as_str()).unwrap_or("?"), opts);
        if opts.split(',').any(|o| o == "ro") {
            a.raise(Risk::High);
            a.effect(1, Tone::Bad, tr!("the filesystem becomes READ-ONLY: services writing to it will fail", "el sistema de ficheros pasa a SOLO LECTURA: los servicios que escriben en él fallarán"));
        }
    }
    if let Some(target) = ops.last() {
        let t = util::abs_path(target);
        if t.is_dir() && !remount {
            let non_empty = std::fs::read_dir(&t).map(|mut d| d.next().is_some()).unwrap_or(false);
            if non_empty {
                a.raise(Risk::Medium);
                a.effect(1, Tone::Warn, trf!(
                    "{} is not empty: its current content will be HIDDEN while the new filesystem is mounted",
                    "{} no está vacío: su contenido actual quedará OCULTO mientras el nuevo sistema de ficheros esté montado",
                    t.display()
                ));
            }
            if ctx.cfg.is_protected(&t) {
                a.raise(Risk::High);
                a.warn(trf!("Mounting over the system path {}.", "Montaje sobre la ruta del sistema {}.", t.display()));
            }
        }
    }
    if a.risk == Risk::Low && !remount {
        a.effect(1, Tone::Warn, tr!("a new filesystem becomes accessible at the mount point", "un nuevo sistema de ficheros pasa a estar accesible en el punto de montaje"));
    }
    Verdict::Risky(a)
}

fn umount(ctx: &Ctx) -> Verdict {
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    let lazy = ctx.args.iter().any(|a| a == "-l" || a == "--lazy");
    let force = ctx.args.iter().any(|a| a == "-f" || a == "--force");
    let all = ctx.args.iter().any(|a| a == "-a" || a == "--all");
    if ops.is_empty() && !all {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("disk", Risk::Medium, if all {
        tr!("Unmount ALL filesystems listed in /etc/fstab", "Desmontar TODOS los sistemas de ficheros de /etc/fstab").to_string()
    } else {
        trf!("Unmount {}", "Desmontar {}", ops.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))
    });
    if all {
        a.raise(Risk::Critical);
    }
    let mounts = util::mounts();
    for o in ops.iter().take(5) {
        let abs = util::abs_path(o);
        let m = mounts.iter().rev().find(|m| Path::new(&m.target) == abs || m.source == **o);
        match m {
            Some(m) => {
                a.effect(1, Tone::Normal, format!("{} ← {} ({})", m.target, m.source, m.fstype));
                a.effect(2, Tone::Bad, tr!("its files become inaccessible to every program and user", "sus ficheros quedan inaccesibles para todos los programas y usuarios"));
                if matches!(m.target.as_str(), "/" | "/usr" | "/var" | "/boot" | "/home" | "/boot/efi") {
                    a.raise(Risk::Critical);
                    a.warn(trf!("{} is a SYSTEM filesystem.", "{} es un sistema de ficheros del SISTEMA.", m.target));
                }
                let users: usize = count_users_of(&m.target);
                if users > 0 {
                    a.raise(Risk::High);
                    a.effect(2, Tone::Bad, trf!("{} processes are using it right now", "{} procesos lo están usando ahora mismo", users));
                }
            }
            None => {
                a.effect(1, Tone::Muted, trf!("{}: not mounted", "{}: no está montado", o));
            }
        }
    }
    if lazy || force {
        a.raise(Risk::High);
        a.warn(tr!(
            "-l/-f detach the filesystem even if it is busy: programs using it can lose data.",
            "-l/-f desconectan el sistema de ficheros aunque esté en uso: los programas que lo usan pueden perder datos."
        ));
    }
    Verdict::Risky(a)
}

/// Processes with cwd or open files under `target` (best effort, own processes when not root).
fn count_users_of(target: &str) -> usize {
    let mut n = 0;
    let t = Path::new(target);
    for p in util::processes().iter().take(4000) {
        let cwd = std::fs::read_link(format!("/proc/{}/cwd", p.pid));
        if let Ok(c) = cwd {
            if c.starts_with(t) && t != Path::new("/") {
                n += 1;
            }
        }
    }
    n
}

fn swapoff(ctx: &Ctx) -> Verdict {
    let all = ctx.args.iter().any(|a| a == "-a" || a == "--all");
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    if !all && ops.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("disk", Risk::Medium, if all { tr!("Disable ALL swap space", "Desactivar TODO el espacio de intercambio (swap)").to_string() } else { trf!("Disable swap on {}", "Desactivar la swap en {}", ops.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) });
    if let Ok(mi) = std::fs::read_to_string("/proc/meminfo") {
        let get = |k: &str| mi.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 1024;
        let used_swap = get("SwapTotal:").saturating_sub(get("SwapFree:"));
        let avail = get("MemAvailable:");
        a.effect(1, Tone::Normal, trf!("swap in use: {} · RAM available: {}", "swap en uso: {} · RAM disponible: {}", human_size(used_swap), human_size(avail)));
        if used_swap > avail {
            a.raise(Risk::Critical);
            a.warn(tr!("There is more data in swap than free RAM: the OOM killer may kill processes.", "Hay más datos en swap que RAM libre: el OOM killer puede matar procesos."));
        } else {
            a.effect(1, Tone::Warn, tr!("swapped pages are moved back to RAM (can be slow)", "las páginas en swap vuelven a la RAM (puede ser lento)"));
        }
    }
    Verdict::Risky(a)
}

fn lvm(ctx: &Ctx) -> Verdict {
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    if ops.is_empty() || ctx.args.iter().any(|a| a == "-t" || a == "--test") {
        return Verdict::Safe;
    }
    let what = ops.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
    let (risk, action, effect) = match ctx.name.as_str() {
        "lvremove" => (Risk::Critical, trf!("Delete the logical volumes {}", "Eliminar los volúmenes lógicos {}", what), tr!("all data on the volumes is lost", "se pierden todos los datos de los volúmenes")),
        "vgremove" => (Risk::Critical, trf!("Delete the volume groups {}", "Eliminar los grupos de volúmenes {}", what), tr!("the group and every logical volume in it are destroyed", "se destruyen el grupo y todos sus volúmenes lógicos")),
        "pvremove" => (Risk::High, trf!("Remove the LVM label from {}", "Quitar la etiqueta LVM de {}", what), tr!("the disk stops being an LVM physical volume", "el disco deja de ser un volumen físico LVM")),
        _ => (Risk::High, trf!("Resize the logical volume {}", "Redimensionar el volumen lógico {}", what), tr!("shrinking a volume below its filesystem size DESTROYS data (use -r/--resizefs)", "reducir un volumen por debajo del tamaño de su sistema de ficheros DESTRUYE datos (usa -r/--resizefs)")),
    };
    let mut a = Analysis::new("disk", risk, action);
    a.effect(1, Tone::Bad, effect);
    if let Some(out) = util::probe("lvs", &["--noheadings", "-o", "lv_path,lv_size", "--units", "g"]) {
        for l in out.lines().filter(|l| ops.iter().any(|o| l.contains(o.as_str()))).take(5) {
            a.effect(2, Tone::Muted, l.trim().to_string());
        }
    }
    a.tip(tr!("Test it first with --test.", "Pruébalo antes con --test."));
    Verdict::Risky(a)
}

fn mdadm(ctx: &Ctx) -> Verdict {
    let danger = ["--stop", "-S", "--remove", "-r", "--fail", "-f", "--zero-superblock", "--create", "-C", "--grow", "-G"];
    let found: Vec<&String> = ctx.args.iter().filter(|a| danger.contains(&a.as_str())).collect();
    if found.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("disk", Risk::High, trf!("Software RAID change: mdadm {}", "Cambio en RAID software: mdadm {}", ctx.args.join(" ")));
    if found.iter().any(|f| matches!(f.as_str(), "--zero-superblock" | "--create" | "-C")) {
        a.raise(Risk::Critical);
        a.effect(1, Tone::Bad, tr!("RAID metadata is overwritten: the existing array cannot be assembled again", "se sobrescriben los metadatos RAID: el array existente no se podrá volver a ensamblar"));
    }
    if found.iter().any(|f| matches!(f.as_str(), "--fail" | "-f" | "--remove" | "-r")) {
        a.effect(1, Tone::Bad, tr!("the array becomes degraded: another disk failure means data loss", "el array queda degradado: un fallo de otro disco implicaría pérdida de datos"));
    }
    if let Ok(s) = std::fs::read_to_string("/proc/mdstat") {
        for l in s.lines().filter(|l| l.starts_with("md")).take(4) {
            a.effect(2, Tone::Muted, l.to_string());
        }
    }
    Verdict::Risky(a)
}

fn zfs(ctx: &Ctx) -> Verdict {
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    let Some(verb) = ops.first().map(|s| s.as_str()) else { return Verdict::Safe };
    let dry = ctx.args.iter().any(|a| a == "-n");
    if dry {
        return Verdict::Safe;
    }
    let rest = ops[1..].iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
    let (risk, effect) = match (ctx.name.as_str(), verb) {
        ("zpool", "destroy") => (Risk::Critical, tr!("the whole pool and ALL its datasets are destroyed", "se destruye el pool completo y TODOS sus datasets")),
        ("zpool", "labelclear") => (Risk::Critical, tr!("the ZFS label of the device is erased", "se borra la etiqueta ZFS del dispositivo")),
        ("zpool", "export" | "offline" | "detach" | "remove" | "split" | "reguid") => (Risk::High, tr!("the pool / device stops being available", "el pool / dispositivo deja de estar disponible")),
        ("zfs", "destroy") => (Risk::Critical, tr!("the dataset or snapshot and its data are deleted", "el dataset o la instantánea y sus datos se borran")),
        ("zfs", "rollback") => (Risk::Critical, tr!("every change made after that snapshot is discarded", "se descartan todos los cambios hechos después de esa instantánea")),
        ("zfs", "set" | "inherit" | "rename" | "unmount" | "promote" | "receive" | "recv") => (Risk::Medium, tr!("dataset properties / layout change", "cambian las propiedades / estructura del dataset")),
        _ => return Verdict::Safe,
    };
    let mut a = Analysis::new("disk", risk, format!("{} {} {}", ctx.name, verb, rest));
    a.effect(1, Tone::Bad, effect);
    if ctx.args.iter().any(|a| a.starts_with("-r") || a.starts_with("-R")) {
        a.raise(Risk::Critical);
        a.effect(1, Tone::Bad, tr!("-r/-R: also children, snapshots and clones", "-r/-R: también hijos, instantáneas y clones"));
    }
    if verb == "destroy" && ctx.name == "zfs" {
        a.tip(tr!("Preview it with: zfs destroy -nv <dataset>", "Previsualízalo con: zfs destroy -nv <dataset>"));
    }
    Verdict::Risky(a)
}

fn cryptsetup(ctx: &Ctx) -> Verdict {
    let ops: Vec<&String> = ctx.args.iter().filter(|a| !a.starts_with('-')).collect();
    let Some(verb) = ops.first().map(|s| s.as_str()) else { return Verdict::Safe };
    let (risk, effect) = match verb {
        "luksFormat" => (Risk::Critical, tr!("the device is formatted as a new encrypted volume: ALL current data is lost", "el dispositivo se formatea como un nuevo volumen cifrado: se pierden TODOS los datos actuales")),
        "erase" | "luksErase" => (Risk::Critical, tr!("all key slots are wiped: the data can NEVER be decrypted again", "se borran todas las ranuras de claves: los datos NUNCA se podrán volver a descifrar")),
        "luksKillSlot" | "luksRemoveKey" => (Risk::High, tr!("a passphrase/key is removed; if it is the last one the data is lost", "se elimina una contraseña/clave; si es la última se pierden los datos")),
        "close" | "luksClose" => (Risk::Medium, tr!("the decrypted mapping disappears (must be unmounted first)", "desaparece el volumen descifrado (debe desmontarse antes)")),
        "reencrypt" | "convert" | "luksChangeKey" => (Risk::High, tr!("the volume header / encryption changes", "cambia la cabecera / cifrado del volumen")),
        _ => return Verdict::Safe,
    };
    let mut a = Analysis::new("disk", risk, format!("cryptsetup {}", ops.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ")));
    a.effect(1, Tone::Bad, effect);
    if let Some(d) = ops.get(1) {
        if d.starts_with("/dev/") {
            describe_device(&mut a, ctx, d);
        }
    }
    a.tip(tr!("Back up the header first: cryptsetup luksHeaderBackup <dev> --header-backup-file <file>", "Guarda antes la cabecera: cryptsetup luksHeaderBackup <dev> --header-backup-file <fichero>"));
    Verdict::Risky(a)
}

fn blkdiscard(ctx: &Ctx) -> Verdict {
    let devs = device_operands(&ctx.args);
    let Some(d) = devs.first() else { return Verdict::Safe };
    let mut a = Analysis::new("disk", Risk::Critical, trf!("Discard (TRIM) every block of {}", "Descartar (TRIM) todos los bloques de {}", d));
    a.effect(0, Tone::Bad, tr!("on SSDs the data is erased instantly and cannot be recovered", "en SSD los datos se borran al instante y no se pueden recuperar"));
    describe_device(&mut a, ctx, d);
    Verdict::Risky(a)
}

fn resize(ctx: &Ctx) -> Verdict {
    let devs = device_operands(&ctx.args);
    let Some(d) = devs.first() else { return Verdict::Safe };
    let size = ctx.args.iter().filter(|a| !a.starts_with('-') && *a != d).last().cloned();
    let mut a = Analysis::new("disk", Risk::High, trf!("Resize the filesystem on {}{}", "Redimensionar el sistema de ficheros de {}{}", d, size.map(|s| format!(" → {}", s)).unwrap_or_default()));
    a.effect(1, Tone::Warn, tr!(
        "an interrupted resize (power cut, crash) can corrupt the filesystem; shrinking requires it to be unmounted",
        "un redimensionado interrumpido (corte de luz, cuelgue) puede corromper el sistema de ficheros; reducir requiere que esté desmontado"
    ));
    a.tip(tr!("Make a backup and run e2fsck -f first.", "Haz una copia y ejecuta antes e2fsck -f."));
    Verdict::Risky(a)
}
