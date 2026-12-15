//! Remaining analyzers: power, users, processes, cron, containers, system /
//! kernel, and the generic fallback.

use super::{category_label, join_cmd, Analysis, Ctx, Risk, Tone, Verdict};
use crate::util::{self, fmt_count, fmt_duration};
use crate::{tr, trf};

// ---------------------------------------------------------------------------
// Power
// ---------------------------------------------------------------------------

pub fn power(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    if args.iter().any(|a| a == "--help" || a == "-h" && ctx.name != "shutdown" || a == "--version") {
        return Verdict::Safe;
    }
    match ctx.name.as_str() {
        "shutdown" => {
            if args.iter().any(|a| a == "-c") {
                return Verdict::Safe; // cancels a scheduled shutdown
            }
            if args.iter().any(|a| a == "-k") {
                return Verdict::Safe; // only sends the wall message
            }
            let reboot = args.iter().any(|a| a == "-r" || a == "--reboot");
            let halt = args.iter().any(|a| a == "-H" || a == "--halt");
            let when = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_else(|| "+1".into());
            let verb = if reboot { "reboot" } else if halt { "halt" } else { "poweroff" };
            let mut v = power_action(ctx, verb);
            if let Verdict::Risky(a) = &mut v {
                a.summary(if when == "now" || when == "+0" {
                    tr!("When: immediately.", "Cuándo: inmediatamente.").to_string()
                } else {
                    trf!("When: {} (cancel with `shutdown -c`).", "Cuándo: {} (cancelar con `shutdown -c`).", when)
                });
            }
            v
        }
        "init" | "telinit" => {
            let lvl = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default();
            match lvl.as_str() {
                "0" => power_action(ctx, "poweroff"),
                "6" => power_action(ctx, "reboot"),
                "1" | "s" | "S" => power_action(ctx, "rescue"),
                "q" | "Q" | "u" | "U" | "" => Verdict::Safe,
                _ => {
                    let mut a = Analysis::new("power", Risk::High, trf!("Change the runlevel to {}", "Cambiar el nivel de ejecución a {}", lvl));
                    a.effect(1, Tone::Bad, tr!("services not belonging to that runlevel are stopped", "se detienen los servicios que no pertenezcan a ese nivel"));
                    Verdict::Risky(a)
                }
            }
        }
        "reboot" | "poweroff" | "halt" => {
            if args.iter().any(|a| a == "--wtmp-only" || a == "-w") {
                return Verdict::Safe;
            }
            power_action(ctx, &ctx.name.clone())
        }
        _ => Verdict::Unknown,
    }
}

/// Shared power analysis (also used by `systemctl reboot` etc.).
pub fn power_action(ctx: &Ctx, verb: &str) -> Verdict {
    let host = util::hostname();
    let (risk, action) = match verb {
        "reboot" | "soft-reboot" | "kexec" => (Risk::High, trf!("REBOOT the machine \"{}\"", "REINICIAR la máquina \"{}\"", host)),
        "poweroff" | "halt" => (Risk::Critical, trf!("SHUT DOWN the machine \"{}\"", "APAGAR la máquina \"{}\"", host)),
        "suspend" | "hibernate" | "hybrid-sleep" => (Risk::High, trf!("Suspend the machine \"{}\"", "Suspender la máquina \"{}\"", host)),
        "rescue" | "emergency" => (Risk::Critical, trf!("Switch \"{}\" to {} mode (single user)", "Pasar \"{}\" a modo {} (monousuario)", host, verb)),
        _ => return Verdict::Unknown,
    };
    let mut a = Analysis::new("power", risk, action);
    a.effect(1, Tone::Bad, tr!("every service stops: websites, databases, shares, VMs and containers become unavailable", "todos los servicios se detienen: webs, bases de datos, recursos compartidos, VMs y contenedores dejan de estar disponibles"));
    if let Some(up) = util::uptime_secs() {
        a.effect(1, Tone::Normal, trf!("uptime: {}", "tiempo encendido: {}", fmt_duration(up)));
    }
    // Logged-in users (from /run/utmp via `who`)
    if let Some(who) = util::probe("who", &[]) {
        let users: Vec<&str> = who.lines().collect();
        if !users.is_empty() {
            let mut names: Vec<String> = users.iter().filter_map(|l| l.split_whitespace().next().map(|s| s.to_string())).collect();
            names.sort();
            names.dedup();
            a.effect(1, Tone::Warn, trf!(
                "{} open sessions will be disconnected ({})",
                "se desconectarán {} sesiones abiertas ({})",
                users.len(),
                names.join(", ")
            ));
        }
    }
    let procs = util::processes();
    a.effect(1, Tone::Muted, trf!("{} running processes", "{} procesos en ejecución", fmt_count(procs.len() as u64)));
    let interesting = ["mysqld", "mariadbd", "postgres", "dockerd", "containerd", "qemu-system-x86", "smbd", "nfsd", "nginx", "apache2", "rsync", "dpkg", "apt", "unattended-upgr", "borg", "restic"];
    let mut found: Vec<String> = procs.iter().filter(|p| interesting.iter().any(|i| p.comm.starts_with(i))).map(|p| p.comm.clone()).collect();
    found.sort();
    found.dedup();
    if !found.is_empty() {
        a.effect(1, Tone::Bad, trf!("important processes running: {}", "procesos importantes en ejecución: {}", found.join(", ")));
        if found.iter().any(|f| f.starts_with("dpkg") || f.starts_with("apt") || f.starts_with("unattended")) {
            a.raise(Risk::Critical);
            a.warn(tr!("A package installation is in progress: interrupting it can leave the system broken.", "Hay una instalación de paquetes en curso: interrumpirla puede dejar el sistema roto."));
        }
    }
    if ctx.ssh().is_some() && verb != "reboot" {
        a.warn(tr!(
            "You are connected remotely: after shutting down nobody will be able to turn it on again without physical / out-of-band access (IPMI, Wake-on-LAN).",
            "Estás conectado en remoto: tras apagarlo nadie podrá volver a encenderlo sin acceso físico / fuera de banda (IPMI, Wake-on-LAN)."
        ));
    } else if ctx.ssh().is_some() {
        a.tip(tr!("Your SSH session will drop; wait a few minutes before reconnecting.", "Tu sesión SSH se cortará; espera unos minutos antes de reconectar."));
    }
    if std::path::Path::new("/var/run/reboot-required").exists() && verb == "reboot" {
        a.effect(1, Tone::Good, tr!("the system indicates that a reboot is required (pending updates)", "el sistema indica que se requiere un reinicio (actualizaciones pendientes)"));
    }
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// Users & groups
// ---------------------------------------------------------------------------

pub fn users(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let has = |o: &[&str]| ctx.args.iter().any(|a| o.contains(&a.as_str()));
    match ctx.name.as_str() {
        "userdel" | "deluser" => {
            let Some(user) = ops.first().cloned() else { return Verdict::Safe };
            let remove_home = has(&["-r", "--remove", "--remove-home", "--remove-all-files"]);
            let mut a = Analysis::new("users", Risk::High, trf!("Delete the user account \"{}\"", "Eliminar la cuenta de usuario \"{}\"", user));
            if ctx.name == "deluser" && ops.len() >= 2 {
                a.action = trf!("Remove the user \"{}\" from the group \"{}\"", "Quitar al usuario \"{}\" del grupo \"{}\"", user, ops[1]);
                a.risk = Risk::Medium;
                if ops[1] == "sudo" || ops[1] == "wheel" || ops[1] == "admin" {
                    a.raise(Risk::High);
                    a.effect(1, Tone::Bad, tr!("the user loses administrator (sudo) rights", "el usuario pierde los permisos de administrador (sudo)"));
                    if user == util::current_user() || std::env::var("SUDO_USER").map(|s| s == user).unwrap_or(false) {
                        a.raise(Risk::Critical);
                        a.warn(tr!("That is YOUR user: you will lose sudo.", "Ese es TU usuario: perderás sudo."));
                    }
                }
                return Verdict::Risky(a);
            }
            match util::user_by_name(&user) {
                Some(u) => {
                    a.effect(1, Tone::Normal, format!("uid {} · home {} · shell {}", u.uid, u.home, u.shell));
                    let procs = util::processes().into_iter().filter(|p| p.uid == u.uid).count();
                    if procs > 0 {
                        a.effect(1, Tone::Bad, trf!("{} processes of this user are running", "hay {} procesos de este usuario en ejecución", procs));
                    }
                    if remove_home {
                        a.raise(Risk::Critical);
                        let st = util::walk_stats(std::path::Path::new(&u.home), 200_000, 800);
                        a.effect(1, Tone::Bad, trf!(
                            "its home {} is DELETED: {} files, {}",
                            "su directorio {} se BORRA: {} ficheros, {}",
                            u.home,
                            fmt_count(st.files),
                            util::human_size(st.bytes)
                        ));
                        a.effect(1, Tone::Bad, tr!("and its mail spool", "y su buzón de correo"));
                    } else {
                        a.effect(1, Tone::Warn, tr!("its files are kept, but will be owned by an unknown UID", "sus ficheros se conservan, pero quedarán a nombre de un UID desconocido"));
                    }
                    let groups = util::groups_of(&user);
                    if groups.iter().any(|g| g == "sudo" || g == "wheel" || g == "admin") {
                        a.effect(1, Tone::Warn, tr!("it is an administrator (sudo) account", "es una cuenta de administrador (sudo)"));
                    }
                    if u.uid < 1000 {
                        a.raise(Risk::Critical);
                        a.warn(tr!("It is a SYSTEM account (UID < 1000): services that run as this user will break.", "Es una cuenta del SISTEMA (UID < 1000): los servicios que se ejecutan con ese usuario dejarán de funcionar."));
                    }
                    if u.name == util::current_user() || std::env::var("SUDO_USER").map(|s| s == u.name).unwrap_or(false) {
                        a.raise(Risk::Critical);
                        a.warn(tr!("That is YOUR own account.", "Esa es TU propia cuenta."));
                    }
                }
                None => {
                    a.effect(1, Tone::Muted, trf!("the user \"{}\" does not exist", "el usuario \"{}\" no existe", user));
                    a.risk = Risk::Low;
                }
            }
            Verdict::Risky(a)
        }
        "usermod" => {
            let Some(user) = ops.last().cloned() else { return Verdict::Safe };
            let mut a = Analysis::new("users", Risk::Medium, trf!("Modify the user account \"{}\"", "Modificar la cuenta de usuario \"{}\"", user));
            let args = &ctx.args;
            let mut i = 0;
            while i < args.len() {
                let o = args[i].as_str();
                let v = args.get(i + 1).cloned().unwrap_or_default();
                match o {
                    "-G" | "--groups" => {
                        if !args.iter().any(|a| a == "-a" || a == "--append" || a == "-aG") {
                            a.raise(Risk::High);
                            let current = util::groups_of(&user);
                            let new: Vec<&str> = v.split(',').collect();
                            let lost: Vec<&String> = current.iter().filter(|g| !new.contains(&g.as_str())).collect();
                            a.effect(1, Tone::Bad, trf!(
                                "-G without -a REPLACES all supplementary groups with: {}",
                                "-G sin -a SUSTITUYE todos los grupos secundarios por: {}",
                                v
                            ));
                            if !lost.is_empty() {
                                a.effect(2, Tone::Bad, trf!("groups that will be lost: {}", "grupos que se perderán: {}", lost.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
                                if lost.iter().any(|g| *g == "sudo" || *g == "wheel" || *g == "admin") {
                                    a.raise(Risk::Critical);
                                    a.warn(tr!("The user will LOSE sudo rights.", "El usuario PERDERÁ los permisos de sudo."));
                                }
                            }
                            a.tip(tr!("Use `usermod -aG group user` to ADD a group.", "Usa `usermod -aG grupo usuario` para AÑADIR un grupo."));
                        } else {
                            a.effect(1, Tone::Warn, trf!("added to groups: {}", "se añade a los grupos: {}", v));
                        }
                        i += 1;
                    }
                    "-aG" => {
                        a.effect(1, Tone::Warn, trf!("added to groups: {}", "se añade a los grupos: {}", v));
                        if v.split(',').any(|g| g == "sudo" || g == "wheel" || g == "docker") {
                            a.raise(Risk::Medium);
                            a.effect(2, Tone::Warn, tr!("this grants administrator-level power", "esto concede poder de nivel administrador"));
                        }
                        i += 1;
                    }
                    "-L" | "--lock" => {
                        a.raise(Risk::High);
                        a.effect(1, Tone::Bad, tr!("the password is locked: the user cannot log in with it", "la contraseña se bloquea: el usuario no podrá entrar con ella"));
                    }
                    "-e" | "--expiredate" => {
                        a.effect(1, Tone::Warn, trf!("account expiry date: {}", "fecha de caducidad de la cuenta: {}", v));
                        i += 1;
                    }
                    "-s" | "--shell" => {
                        a.effect(1, Tone::Warn, trf!("login shell → {}", "shell de inicio → {}", v));
                        if v.ends_with("nologin") || v.ends_with("false") {
                            a.raise(Risk::High);
                            a.effect(2, Tone::Bad, tr!("the user can no longer log in interactively", "el usuario ya no podrá iniciar sesión de forma interactiva"));
                        }
                        i += 1;
                    }
                    "-d" | "--home" => {
                        a.effect(1, Tone::Warn, trf!("home directory → {}", "directorio personal → {}", v));
                        i += 1;
                    }
                    "-u" | "--uid" => {
                        a.raise(Risk::High);
                        a.effect(1, Tone::Bad, trf!("UID → {}: files outside the home keep the old UID", "UID → {}: los ficheros fuera del home conservan el UID antiguo", v));
                        i += 1;
                    }
                    "-l" | "--login" => {
                        a.raise(Risk::High);
                        a.effect(1, Tone::Bad, trf!("login name → {} (scripts, SSH config and sudoers using the old name will break)", "nombre de usuario → {} (fallarán scripts, configuración SSH y sudoers con el nombre antiguo)", v));
                        i += 1;
                    }
                    _ => {}
                }
                i += 1;
            }
            Verdict::Risky(a)
        }
        "passwd" => {
            let flags: Vec<&String> = ctx.args.iter().filter(|a| a.starts_with('-')).collect();
            if flags.iter().any(|f| matches!(f.as_str(), "-S" | "--status" | "-a" | "--all")) {
                return Verdict::Safe;
            }
            let target = ops.first().cloned().unwrap_or_else(util::current_user);
            if flags.is_empty() && ops.is_empty() {
                return Verdict::Safe; // changing your own password (passwd asks the old one)
            }
            let mut a = Analysis::new("users", Risk::Medium, trf!("Change the password settings of \"{}\"", "Cambiar la configuración de contraseña de \"{}\"", target));
            if flags.iter().any(|f| f.as_str() == "-d" || f.as_str() == "--delete") {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, tr!("the password is DELETED: the account may be accessible without password", "la contraseña se BORRA: la cuenta puede quedar accesible sin contraseña"));
            } else if flags.iter().any(|f| f.as_str() == "-l" || f.as_str() == "--lock") {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, tr!("the password is locked", "la contraseña se bloquea"));
            } else if flags.iter().any(|f| f.as_str() == "-e" || f.as_str() == "--expire") {
                a.effect(1, Tone::Warn, tr!("the user must change the password at next login", "el usuario deberá cambiar la contraseña en el próximo inicio"));
            } else {
                a.effect(1, Tone::Warn, tr!("the current password stops working", "la contraseña actual deja de funcionar"));
            }
            if target == "root" {
                a.raise(Risk::High);
            }
            Verdict::Risky(a)
        }
        "groupdel" | "delgroup" => {
            let Some(g) = ops.first().cloned() else { return Verdict::Safe };
            let mut a = Analysis::new("users", Risk::High, trf!("Delete the group \"{}\"", "Eliminar el grupo \"{}\"", g));
            a.effect(1, Tone::Bad, tr!("members lose the permissions granted through this group", "los miembros pierden los permisos concedidos a través de este grupo"));
            if matches!(g.as_str(), "sudo" | "wheel" | "admin" | "adm" | "root" | "docker" | "ssh" | "systemd-journal") {
                a.raise(Risk::Critical);
            }
            Verdict::Risky(a)
        }
        "gpasswd" => {
            if !has(&["-d", "--delete", "-M", "--members", "-r", "--remove-password", "-A", "--administrators"]) {
                if has(&["-a", "--add"]) {
                    let mut a = Analysis::new("users", Risk::Low, trf!("Add a user to a group: gpasswd {}", "Añadir un usuario a un grupo: gpasswd {}", ctx.args.join(" ")));
                    a.effect(1, Tone::Warn, tr!("the user gains the permissions of that group", "el usuario obtiene los permisos de ese grupo"));
                    return Verdict::Risky(a);
                }
                return Verdict::Safe;
            }
            let mut a = Analysis::new("users", Risk::Medium, trf!("Change group membership: gpasswd {}", "Cambiar miembros de un grupo: gpasswd {}", ctx.args.join(" ")));
            if has(&["-M", "--members"]) {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, tr!("-M REPLACES the whole member list", "-M SUSTITUYE toda la lista de miembros"));
            }
            if ops.iter().any(|o| o == "sudo" || o == "wheel" || o == "admin") {
                a.raise(Risk::High);
            }
            Verdict::Risky(a)
        }
        "chpasswd" | "chage" => {
            if ctx.name == "chage" && has(&["-l", "--list"]) {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("users", Risk::Medium, trf!("{}: change password / ageing data", "{}: cambiar contraseñas / caducidad", ctx.name));
            a.effect(1, Tone::Warn, tr!("users may be forced to change password or be locked out when it expires", "los usuarios pueden verse obligados a cambiar la contraseña o quedar bloqueados al caducar"));
            Verdict::Risky(a)
        }
        _ => Verdict::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

const VITAL: &[&str] = &["systemd", "init", "sshd", "dbus-daemon", "systemd-journald", "systemd-logind", "systemd-udevd", "systemd-networkd", "NetworkManager", "dockerd", "containerd", "mysqld", "mariadbd", "postgres", "rsyslogd", "cron", "smbd", "nfsd", "sudo", "bash", "login"];

fn signal_name(args: &[String]) -> String {
    for (i, a) in args.iter().enumerate() {
        if a == "-s" || a == "--signal" {
            return args.get(i + 1).cloned().unwrap_or_default().to_uppercase();
        }
        if let Some(s) = a.strip_prefix("--signal=") {
            return s.to_uppercase();
        }
        if a.starts_with('-') && a.len() > 1 && !a.starts_with("--") {
            let s = &a[1..];
            if s.chars().all(|c| c.is_ascii_alphanumeric()) && !matches!(s, "l" | "L" | "u" | "f" | "x" | "e" | "i" | "v" | "n" | "o" | "w") {
                return s.to_uppercase();
            }
        }
    }
    "TERM".into()
}

fn signal_desc(sig: &str) -> String {
    let s = sig.trim_start_matches("SIG");
    match s {
        "9" | "KILL" => tr!("SIGKILL: the process dies instantly WITHOUT saving or cleaning up (possible data corruption)", "SIGKILL: el proceso muere al instante SIN guardar ni limpiar (posible corrupción de datos)").into(),
        "15" | "TERM" => tr!("SIGTERM: asks the process to terminate cleanly", "SIGTERM: pide al proceso que termine de forma ordenada").into(),
        "1" | "HUP" => tr!("SIGHUP: usually reloads configuration (or terminates)", "SIGHUP: normalmente recarga la configuración (o termina)").into(),
        "2" | "INT" => tr!("SIGINT: like pressing Ctrl+C", "SIGINT: como pulsar Ctrl+C").into(),
        "19" | "STOP" => tr!("SIGSTOP: freezes the process until SIGCONT", "SIGSTOP: congela el proceso hasta recibir SIGCONT").into(),
        "0" => tr!("signal 0: only checks that the process exists", "señal 0: solo comprueba que el proceso existe").into(),
        _ => trf!("signal {}", "señal {}", s),
    }
}

pub fn processes(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    if args.iter().any(|a| a == "-l" || a == "-L" || a == "--list" || a == "--table" || a == "--help" || a == "-V" || a == "--version") {
        return Verdict::Safe;
    }
    let sig = signal_name(args);
    if sig == "0" || sig == "CONT" || sig == "18" {
        return Verdict::Safe;
    }
    let all = util::processes();
    let mut targets: Vec<util::Proc> = Vec::new();
    match ctx.name.as_str() {
        "kill" => {
            let mut skip = false;
            for a in args {
                if skip {
                    skip = false;
                    continue;
                }
                if a == "-s" || a == "-n" || a == "--signal" {
                    skip = true;
                    continue;
                }
                if a.starts_with('-') && !a.chars().skip(1).all(|c| c.is_ascii_digit()) {
                    continue;
                }
                if let Ok(pid) = a.parse::<i32>() {
                    if pid == -1 {
                        let mut ana = Analysis::new("processes", Risk::Critical, tr!("Send a signal to EVERY process you can reach (kill -1)", "Enviar una señal a TODOS los procesos que puedas (kill -1)"));
                        ana.effect(1, Tone::Bad, signal_desc(&sig));
                        ana.effect(1, Tone::Bad, tr!("as root this kills practically the whole system (including your session)", "como root esto mata prácticamente todo el sistema (incluida tu sesión)"));
                        return Verdict::Risky(ana);
                    }
                    if pid > 0 {
                        if let Some(p) = all.iter().find(|p| p.pid == pid) {
                            targets.push(p.clone());
                        }
                    } else if pid < -1 || pid == 0 {
                        let pg = -pid;
                        let pgid_members: Vec<util::Proc> = all.iter().filter(|p| pgid_of(p.pid) == Some(pg)).cloned().collect();
                        targets.extend(pgid_members);
                    }
                } else if a.starts_with('%') {
                    return Verdict::Safe; // job spec of the current shell
                }
            }
        }
        _ => {
            // killall / pkill: find matching processes with pgrep semantics.
            let ops: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
            let full = args.iter().any(|a| a == "-f" || a == "--full");
            let exact = ctx.name == "killall" && !args.iter().any(|a| a == "-r" || a == "--regexp");
            let user_filter = args.iter().position(|a| a == "-u" || a == "--user").and_then(|i| args.get(i + 1)).and_then(|u| util::user_by_name(u)).map(|u| u.uid);
            for p in &all {
                if p.pid == std::process::id() as i32 {
                    continue;
                }
                if let Some(uid) = user_filter {
                    if p.uid != uid {
                        continue;
                    }
                }
                let hay = if full { &p.cmdline } else { &p.comm };
                let matched = ops.iter().any(|o| {
                    if user_filter.is_some() && ops.len() == 1 && Some(*o) == args.iter().position(|a| a == "-u" || a == "--user").and_then(|i| args.get(i + 1)) {
                        return true;
                    }
                    if exact {
                        p.comm == **o || p.cmdline.split_whitespace().next().map(|c| c.rsplit('/').next() == Some(o.as_str())).unwrap_or(false)
                    } else {
                        hay.contains(o.as_str())
                    }
                });
                if matched || (ops.is_empty() && user_filter.is_some()) {
                    targets.push(p.clone());
                }
            }
        }
    }
    let me = std::process::id() as i32;
    let parent = util::read_proc(me).map(|p| p.ppid).unwrap_or(0);
    targets.retain(|p| p.pid != me && p.pid != parent);
    if targets.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("processes", Risk::Medium, trf!(
        "Send {} to {} process(es)",
        "Enviar {} a {} proceso(s)",
        if sig.chars().all(|c| c.is_ascii_digit()) { format!("signal {}", sig) } else { format!("SIG{}", sig.trim_start_matches("SIG")) },
        targets.len()
    ));
    a.summary(signal_desc(&sig));
    if sig == "9" || sig == "KILL" || sig == "SIGKILL" {
        a.raise(Risk::High);
    }
    for p in targets.iter().take(8) {
        let cmd = if p.cmdline.is_empty() { format!("[{}]", p.comm) } else { crate::ui::truncate(&p.cmdline, 60) };
        a.effect(1, Tone::Bad, format!("PID {} · {} · {}", p.pid, util::user_name(p.uid), cmd));
        if p.pid == 1 {
            a.raise(Risk::Critical);
            a.warn(tr!("PID 1 is the init system: killing it crashes the whole machine (kernel panic).", "PID 1 es el sistema init: matarlo bloquea toda la máquina (kernel panic)."));
        }
        if VITAL.iter().any(|v| p.comm == *v) {
            a.raise(Risk::High);
            a.warn(trf!("\"{}\" is a vital system process.", "\"{}\" es un proceso vital del sistema.", p.comm));
            if p.comm == "sshd" && ctx.ssh().is_some() {
                ctx.lockout_warning(&mut a);
            }
        }
    }
    if targets.len() > 8 {
        a.effect(1, Tone::Muted, trf!("… and {} more", "… y {} más", targets.len() - 8));
    }
    if targets.len() > 20 {
        a.raise(Risk::High);
    }
    if ctx.name != "kill" {
        a.tip(trf!(
            "Check the list first with: pgrep -a {}",
            "Revisa antes la lista con: pgrep -a {}",
            ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect::<Vec<_>>().join(" ")
        ));
    }
    Verdict::Risky(a)
}

fn pgid_of(pid: i32) -> Option<i32> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    let close = stat.rfind(')')?;
    stat[close + 1..].split_whitespace().nth(2)?.parse().ok()
}

// ---------------------------------------------------------------------------
// Cron
// ---------------------------------------------------------------------------

pub fn cron(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    let user = args.iter().position(|a| a == "-u").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(util::current_user);
    let count_jobs = || -> Option<usize> {
        let out = if user == util::current_user() { util::run_cmd("crontab", &["-l"], 3000) } else { util::run_cmd("crontab", &["-l", "-u", &user], 3000) }?;
        if out.code != 0 {
            return Some(0);
        }
        Some(out.stdout.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count())
    };
    if args.iter().any(|a| a == "-r") {
        let mut a = Analysis::new("cron", Risk::High, trf!("Delete ALL scheduled tasks (crontab) of \"{}\"", "Borrar TODAS las tareas programadas (crontab) de \"{}\"", user));
        a.summary(tr!(
            "crontab -r removes the whole table without asking. It is right next to -e on the keyboard: a classic typo.",
            "crontab -r borra la tabla completa sin preguntar. Está justo al lado de -e en el teclado: un error clásico."
        ));
        match count_jobs() {
            Some(0) => {
                a.effect(1, Tone::Good, tr!("the crontab is currently empty", "la crontab está vacía ahora mismo"));
                a.risk = Risk::Low;
            }
            Some(n) => {
                a.effect(1, Tone::Bad, trf!("{} active jobs will be lost (backups, renewals, cleanups...)", "se perderán {} tareas activas (copias, renovaciones, limpiezas...)", n));
            }
            None => {}
        }
        a.tip(tr!("Save a copy first: crontab -l > crontab.bak", "Guarda antes una copia: crontab -l > crontab.bak"));
        return Verdict::Risky(a);
    }
    let ops: Vec<&String> = args.iter().filter(|a| !a.starts_with('-') && Some(*a) != args.iter().position(|x| x == "-u").and_then(|i| args.get(i + 1))).collect();
    if let Some(file) = ops.first() {
        let mut a = Analysis::new("cron", Risk::High, trf!("Replace the crontab of \"{}\" with {}", "Sustituir la crontab de \"{}\" por {}", user, file));
        if let Some(n) = count_jobs() {
            a.effect(1, Tone::Bad, trf!("the {} current jobs are replaced", "se sustituyen las {} tareas actuales", n));
        }
        if file.as_str() != "-" {
            if let Ok(t) = std::fs::read_to_string(file) {
                let n = t.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count();
                a.effect(1, Tone::Warn, trf!("new content: {} jobs", "contenido nuevo: {} tareas", n));
            }
        }
        return Verdict::Risky(a);
    }
    Verdict::Safe
}

// ---------------------------------------------------------------------------
// Containers & VMs
// ---------------------------------------------------------------------------

pub fn containers(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let w: Vec<&str> = ops.iter().map(|s| s.as_str()).collect();
    let force = ctx.args.iter().any(|a| a == "-f" || a == "--force");
    let volumes = ctx.args.iter().any(|a| a == "-v" || a == "--volumes");
    let all = ctx.args.iter().any(|a| a == "-a" || a == "--all");
    let name = ctx.name.as_str();
    let (risk, action, effect): (Risk, String, String) = match (name, w.as_slice()) {
        ("docker" | "podman", ["system", "prune", ..]) => (if all || volumes { Risk::Critical } else { Risk::High }, tr!("Clean up Docker: remove stopped containers, unused networks, images and build cache", "Limpiar Docker: eliminar contenedores parados, redes sin uso, imágenes y caché").into(), if volumes { tr!("--volumes: UNUSED VOLUMES ARE DELETED, including the data of stopped containers (databases!)", "--volumes: se BORRAN LOS VOLÚMENES SIN USO, incluidos los datos de contenedores parados (¡bases de datos!)").into() } else { tr!("stopped containers and dangling images disappear", "desaparecen los contenedores parados y las imágenes huérfanas").into() }),
        ("docker" | "podman", ["volume", "rm" | "prune", ..]) => (Risk::Critical, trf!("Delete Docker volumes: {}", "Borrar volúmenes Docker: {}", w[2..].join(", ")), tr!("the persistent data stored in the volumes is deleted permanently", "los datos persistentes guardados en los volúmenes se borran para siempre").into()),
        ("docker" | "podman", ["rm" | "container", ..]) if w.first() == Some(&"rm") || w.get(1) == Some(&"rm") || w.get(1) == Some(&"prune") => (if force { Risk::High } else { Risk::Medium }, trf!("Remove containers: {}", "Eliminar contenedores: {}", w.iter().skip_while(|x| **x == "container" || **x == "rm" || **x == "prune").cloned().collect::<Vec<_>>().join(", ")), tr!("the container and every change inside it not stored in a volume are lost", "se pierden el contenedor y todos los cambios dentro de él que no estén en un volumen").into()),
        ("docker" | "podman", ["rmi" | "image", ..]) if w[0] == "rmi" || matches!(w.get(1), Some(&"rm") | Some(&"prune")) => (Risk::Low, tr!("Remove container images", "Eliminar imágenes de contenedores").into(), tr!("images must be downloaded / built again to be used", "las imágenes tendrán que descargarse / construirse de nuevo").into()),
        ("docker" | "podman", ["stop" | "kill" | "restart" | "pause", ..]) => (Risk::Medium, trf!("{} containers: {}", "{} contenedores: {}", w[0], w[1..].join(", ")), tr!("the services inside the containers become unavailable", "los servicios dentro de los contenedores dejan de estar disponibles").into()),
        ("docker" | "podman", ["network", "rm" | "prune", ..]) => (Risk::Medium, tr!("Remove Docker networks", "Eliminar redes Docker").into(), tr!("containers attached to them lose connectivity", "los contenedores conectados pierden la conectividad").into()),
        ("docker" | "podman", ["compose", "down", ..]) | ("docker-compose", ["down", ..]) => (if volumes { Risk::Critical } else { Risk::Medium }, tr!("Stop and remove the compose stack", "Detener y eliminar el stack de compose").into(), if volumes { tr!("-v: the named volumes of the stack are DELETED too", "-v: también se BORRAN los volúmenes con nombre del stack").into() } else { tr!("containers and networks of the stack are removed (volumes are kept)", "se eliminan los contenedores y redes del stack (se conservan los volúmenes)").into() }),
        ("kubectl", ["delete", ..]) => (if w.contains(&"namespace") || w.contains(&"ns") || all || w.contains(&"pv") || w.contains(&"pvc") { Risk::Critical } else { Risk::High }, trf!("Kubernetes: delete {}", "Kubernetes: borrar {}", w[1..].join(" ")), tr!("the resources are removed from the cluster (pods are terminated; namespaces take everything inside)", "los recursos se eliminan del clúster (los pods se terminan; los namespaces arrastran todo lo que contienen)").into()),
        ("kubectl", ["drain" | "cordon" | "scale" | "rollout" | "apply" | "replace" | "patch" | "edit", ..]) => (Risk::Medium, format!("kubectl {}", w.join(" ")), tr!("the live cluster state changes", "el estado del clúster en producción cambia").into()),
        ("helm", ["uninstall" | "delete" | "rollback", ..]) => (Risk::High, format!("helm {}", w.join(" ")), tr!("the release resources are removed / reverted in the cluster", "los recursos del release se eliminan / revierten en el clúster").into()),
        ("virsh", ["destroy", ..]) => (Risk::High, trf!("Force power-off of the VM {}", "Apagado forzado de la VM {}", w.get(1).unwrap_or(&"")), tr!("like pulling the plug: the guest may lose data", "como desenchufarla: el invitado puede perder datos").into()),
        ("virsh", ["undefine", ..]) => (Risk::Critical, trf!("Delete the definition of the VM {}", "Borrar la definición de la VM {}", w.get(1).unwrap_or(&"")), tr!("the VM disappears from libvirt (with --remove-all-storage its disks are deleted too)", "la VM desaparece de libvirt (con --remove-all-storage también se borran sus discos)").into()),
        ("virsh", ["shutdown" | "reboot" | "suspend" | "reset", ..]) => (Risk::Medium, format!("virsh {}", w.join(" ")), tr!("the virtual machine stops being available", "la máquina virtual deja de estar disponible").into()),
        ("lxc", ["delete" | "stop" | "restart", ..]) => (if w[0] == "delete" { Risk::Critical } else { Risk::Medium }, format!("lxc {}", w.join(" ")), tr!("the container (and in delete, its data) is affected", "el contenedor (y en delete, sus datos) se ve afectado").into()),
        ("qm" | "pct", ["destroy", ..]) => (Risk::Critical, trf!("Proxmox: destroy guest {}", "Proxmox: destruir el invitado {}", w.get(1).unwrap_or(&"")), tr!("the VM/CT and its disks are deleted", "la VM/CT y sus discos se borran").into()),
        ("qm" | "pct", ["stop" | "shutdown" | "reset" | "reboot" | "rollback", ..]) => (Risk::Medium, format!("{} {}", name, w.join(" ")), tr!("the guest stops being available", "el invitado deja de estar disponible").into()),
        _ => return Verdict::Safe,
    };
    let mut a = Analysis::new("containers", risk, action);
    a.effect(1, Tone::Bad, effect);
    if force {
        a.effect(1, Tone::Warn, tr!("-f: running objects are removed too, without a clean stop", "-f: también se eliminan los objetos en ejecución, sin parada limpia"));
    }
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// System / kernel
// ---------------------------------------------------------------------------

pub fn system(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    let ops: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let mut a = match ctx.name.as_str() {
        "sysctl" => {
            let writes: Vec<&String> = args.iter().filter(|a| a.contains('=') && !a.starts_with('-')).collect();
            let load = args.iter().any(|a| a == "-p" || a == "--load" || a == "--system" || a.starts_with("-p"));
            if writes.is_empty() && !load {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("system", Risk::Medium, tr!("Change kernel parameters (sysctl)", "Cambiar parámetros del kernel (sysctl)"));
            for w in &writes {
                let (k, v) = w.split_once('=').unwrap_or((w, ""));
                let cur = std::fs::read_to_string(format!("/proc/sys/{}", k.replace('.', "/"))).map(|s| s.trim().to_string()).unwrap_or_else(|_| "?".into());
                a.effect(1, Tone::Warn, format!("{}: {} → {}", k, cur, v));
                if k.starts_with("net.ipv4.ip_forward") || k.contains("disable_ipv6") || k.starts_with("vm.overcommit") || k.starts_with("kernel.panic") || k.starts_with("net.ipv4.conf") {
                    a.raise(Risk::High);
                }
            }
            if load {
                a.effect(1, Tone::Warn, tr!("all values from the sysctl configuration files are applied", "se aplican todos los valores de los ficheros de configuración de sysctl"));
            }
            a.summary(tr!("Changes apply instantly to the running kernel.", "Los cambios se aplican al instante al kernel en ejecución."));
            a
        }
        "rmmod" | "modprobe" => {
            let removing = ctx.name == "rmmod" || args.iter().any(|a| a == "-r" || a == "--remove");
            if !removing || ops.is_empty() {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("system", Risk::High, trf!("Unload kernel modules: {}", "Descargar módulos del kernel: {}", ops.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
            let modules = std::fs::read_to_string("/proc/modules").unwrap_or_default();
            for m in &ops {
                let mname = m.replace('-', "_");
                if let Some(l) = modules.lines().find(|l| l.split_whitespace().next() == Some(mname.as_str())) {
                    let f: Vec<&str> = l.split_whitespace().collect();
                    let users = f.get(2).unwrap_or(&"0");
                    let by = f.get(3).unwrap_or(&"-").trim_end_matches(',');
                    a.effect(1, Tone::Bad, trf!("{}: used by {} ({})", "{}: en uso por {} ({})", m, users, by));
                } else {
                    a.effect(1, Tone::Muted, trf!("{}: not loaded", "{}: no está cargado", m));
                }
            }
            a.effect(1, Tone::Bad, tr!("the hardware/feature provided by the module stops working (network card, storage, filesystem...)", "el hardware/función que da el módulo deja de funcionar (tarjeta de red, almacenamiento, sistema de ficheros...)"));
            a
        }
        "update-grub" | "grub-mkconfig" | "grub-install" => {
            if ctx.name == "grub-mkconfig" && !args.iter().any(|a| a.starts_with("-o") || a.starts_with("--output")) {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("system", Risk::High, trf!("Rewrite the boot loader configuration ({})", "Reescribir la configuración del gestor de arranque ({})", ctx.name));
            a.effect(1, Tone::Bad, tr!("a mistake here can leave the machine UNABLE TO BOOT", "un error aquí puede dejar la máquina SIN ARRANCAR"));
            if ctx.name == "grub-install" {
                a.raise(Risk::Critical);
                a.effect(1, Tone::Bad, trf!("the boot sector / EFI entry of {} is overwritten", "se sobrescribe el sector de arranque / entrada EFI de {}", ops.first().map(|s| s.as_str()).unwrap_or("?")));
            }
            a
        }
        "update-initramfs" => {
            if !args.iter().any(|a| a == "-u" || a == "-c" || a == "-d" || a == "-k") {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("system", Risk::Medium, tr!("Regenerate the initramfs (early boot image)", "Regenerar el initramfs (imagen de arranque temprano)"));
            if args.iter().any(|a| a == "-d") {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, tr!("-d DELETES the initramfs: that kernel will not boot", "-d BORRA el initramfs: ese kernel no podrá arrancar"));
            } else {
                a.effect(1, Tone::Warn, tr!("if generation fails or is interrupted, the next boot may fail", "si la generación falla o se interrumpe, el próximo arranque puede fallar"));
            }
            a
        }
        "timedatectl" | "date" | "hwclock" => {
            let sets = match ctx.name.as_str() {
                "timedatectl" => ops.first().map(|o| o.starts_with("set-")).unwrap_or(false),
                "date" => args.iter().any(|a| a == "-s" || a.starts_with("--set")) || (ops.len() == 1 && ops[0].chars().all(|c| c.is_ascii_digit() || c == '.') && ops[0].len() >= 8),
                _ => args.iter().any(|a| a == "-w" || a == "--systohc" || a == "-s" || a == "--hctosys" || a == "--set"),
            };
            if !sets {
                return Verdict::Safe;
            }
            let mut a = Analysis::new("system", Risk::Medium, trf!("Change the system clock / time settings ({})", "Cambiar el reloj / configuración horaria ({})", args.join(" ")));
            a.effect(1, Tone::Warn, tr!(
                "a wrong clock breaks TLS certificates, Kerberos, 2FA codes, logs ordering and scheduled jobs",
                "un reloj incorrecto rompe certificados TLS, Kerberos, códigos 2FA, el orden de los registros y las tareas programadas"
            ));
            a
        }
        _ => return Verdict::Unknown,
    };
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

// ---------------------------------------------------------------------------
// Generic
// ---------------------------------------------------------------------------

/// Generic warning for guarded commands without a specific analyzer.
pub fn generic(ctx: &Ctx, category: &str) -> Analysis {
    let mut a = Analysis::new(category, Risk::Medium, trf!(
        "Run \"{}\", marked as critical ({})",
        "Ejecutar \"{}\", marcado como crítico ({})",
        ctx.name,
        category_label(category)
    ));
    a.summary(tr!(
        "This command is in the bash-guard list of critical commands. bash-guard has no detailed simulation for it, so review the arguments carefully.",
        "Este comando está en la lista de comandos críticos de bash-guard. No hay simulación detallada para él, así que revisa los argumentos con atención."
    ));
    a.effect(1, Tone::Normal, trf!("command: {}", "comando: {}", join_cmd(&ctx.name, &ctx.args)));
    if let Some(p) = util::which(&ctx.name) {
        a.effect(1, Tone::Muted, trf!("program: {}", "programa: {}", p.display()));
    }
    a
}
