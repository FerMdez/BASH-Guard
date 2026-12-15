//! Firewall analyzer: iptables family, nftables, ufw, firewalld, ebtables, arptables.

use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::args;
use crate::util;
use crate::{tr, trf};

pub fn analyze(ctx: &Ctx) -> Verdict {
    let n = ctx.name.as_str();
    if n.ends_with("-restore") {
        return restore(ctx);
    }
    match n {
        "nft" => nft(ctx),
        "ufw" => ufw(ctx),
        "firewall-cmd" => firewalld(ctx),
        _ if n.starts_with("iptables") || n.starts_with("ip6tables") || n == "ebtables" || n == "arptables" => iptables(ctx),
        _ => Verdict::Unknown,
    }
}

/// Number of rules currently loaded (only readable as root).
fn count_iptables_rules(prog: &str, table: &str) -> Option<usize> {
    if !util::is_root() {
        return None;
    }
    let out = util::probe(prog, &["-t", table, "-S"])?;
    Some(out.lines().filter(|l| l.starts_with("-A ")).count())
}

fn iptables(ctx: &Ctx) -> Verdict {
    let p = args::parse(
        &ctx.args,
        "tjigoPsdpDIRANXFZLESCmf",
        &["table", "jump", "in-interface", "out-interface", "source", "destination", "protocol", "dport", "sport", "policy", "match", "goto"],
    );
    // Read-only operations.
    let has = |s: char, l: &str| p.has(s, l);
    if p.has_long("help") || p.has_long("version") || p.shorts.contains(&'h') || p.shorts.contains(&'V') {
        return Verdict::Safe;
    }
    if has('L', "list") || has('S', "list-rules") || has('C', "check") {
        // `-L -Z` zeroes counters as well.
        if !has('Z', "zero") {
            return Verdict::Safe;
        }
    }
    let table = p.value("-t", "--table").unwrap_or("filter").to_string();
    let prog = ctx.name.clone();
    let chain_of = |short: &str, long: &str| -> String {
        p.value(short, long).unwrap_or("").to_string()
    };
    let target = p.value("-j", "--jump").unwrap_or("").to_string();

    let mut a;
    if has('F', "flush") {
        let chain = chain_of("-F", "--flush");
        let what = if chain.is_empty() { tr!("ALL chains", "TODAS las cadenas").to_string() } else { trf!("chain {}", "cadena {}", chain) };
        a = Analysis::new("firewall", Risk::Critical, trf!(
            "Delete every firewall rule of {} in table \"{}\"",
            "Borrar todas las reglas del cortafuegos de {} en la tabla \"{}\"",
            what,
            table
        ));
        a.summary(tr!(
            "-F (flush) removes the rules immediately. What happens next depends on the default policy of each chain.",
            "-F (flush) elimina las reglas al instante. Lo que pase después depende de la política por defecto de cada cadena."
        ));
        match count_iptables_rules(&prog, &table) {
            Some(n) => {
                a.effect(1, Tone::Bad, trf!("{} rules currently loaded will be removed", "Se eliminarán {} reglas cargadas actualmente", n));
            }
            None => {
                a.effect(1, Tone::Muted, tr!("(current rules can only be counted as root)", "(las reglas actuales solo se pueden contar como root)"));
            }
        }
        if util::is_root() {
            if let Some(out) = util::probe(&prog, &["-t", &table, "-S"]) {
                for l in out.lines().filter(|l| l.starts_with("-P ")) {
                    let f: Vec<&str> = l.split_whitespace().collect();
                    if f.len() == 3 {
                        let tone = if f[2] == "DROP" || f[2] == "REJECT" { Tone::Bad } else { Tone::Warn };
                        a.effect(1, tone, trf!("chain {}: default policy {} will apply to ALL traffic", "cadena {}: se aplicará la política {} a TODO el tráfico", f[1], f[2]));
                        if f[2] == "DROP" && (f[1] == "INPUT" || f[1] == "OUTPUT") {
                            a.warn(trf!(
                                "The {} policy is DROP: with no rules, ALL traffic (SSH included) will be blocked.",
                                "La política de {} es DROP: sin reglas se bloqueará TODO el tráfico (SSH incluido).",
                                f[1]
                            ));
                        }
                    }
                }
            }
        }
        a.effect(1, Tone::Bad, tr!(
            "if the default policy is ACCEPT the server will be fully EXPOSED; if it is DROP, everything will be blocked",
            "si la política por defecto es ACCEPT el servidor quedará totalmente EXPUESTO; si es DROP, se bloqueará todo"
        ));
        ctx.lockout_warning(&mut a);
    } else if has('P', "policy") {
        let chain = chain_of("-P", "--policy");
        let pol = p.operands.first().cloned().unwrap_or_default();
        a = Analysis::new("firewall", Risk::High, trf!(
            "Set the default policy of chain {} to {}",
            "Cambiar la política por defecto de la cadena {} a {}",
            chain,
            pol
        ));
        a.summary(tr!(
            "The policy decides what happens to every packet that no rule matches.",
            "La política decide qué ocurre con cada paquete que no coincide con ninguna regla."
        ));
        if pol == "DROP" || pol == "REJECT" {
            a.raise(Risk::Critical);
            a.effect(1, Tone::Bad, tr!(
                "all traffic not explicitly allowed will be dropped",
                "todo el tráfico no permitido explícitamente será descartado"
            ));
            if chain == "INPUT" || chain == "OUTPUT" || chain == "FORWARD" {
                ctx.lockout_warning(&mut a);
            }
        } else if pol == "ACCEPT" {
            a.effect(1, Tone::Bad, tr!(
                "all traffic not explicitly blocked will be accepted (less protection)",
                "se aceptará todo el tráfico no bloqueado explícitamente (menos protección)"
            ));
        }
    } else if has('X', "delete-chain") {
        let chain = chain_of("-X", "--delete-chain");
        a = Analysis::new("firewall", Risk::High, if chain.is_empty() {
            trf!("Delete all user-defined chains in table \"{}\"", "Borrar todas las cadenas definidas por el usuario en la tabla \"{}\"", table)
        } else {
            trf!("Delete the chain {}", "Borrar la cadena {}", chain)
        });
        a.effect(1, Tone::Bad, tr!("the chains (and their organisation) disappear", "las cadenas (y su organización) desaparecen"));
    } else if has('D', "delete") || has('R', "replace") {
        let del = has('D', "delete");
        let chain = if del { chain_of("-D", "--delete") } else { chain_of("-R", "--replace") };
        a = Analysis::new("firewall", Risk::High, if del {
            trf!("Delete a firewall rule from chain {}", "Borrar una regla del cortafuegos de la cadena {}", chain)
        } else {
            trf!("Replace a firewall rule in chain {}", "Sustituir una regla del cortafuegos en la cadena {}", chain)
        });
        a.effect(1, Tone::Bad, tr!(
            "the traffic that rule was allowing or blocking will now follow the next rules / the policy",
            "el tráfico que esa regla permitía o bloqueaba seguirá ahora las siguientes reglas / la política"
        ));
        if chain == "INPUT" {
            ctx.lockout_warning(&mut a);
        }
    } else if has('A', "append") || has('I', "insert") {
        let chain = if has('A', "append") { chain_of("-A", "--append") } else { chain_of("-I", "--insert") };
        let pos = if has('A', "append") { tr!("at the end of", "al final de") } else { tr!("at the beginning of", "al principio de") };
        a = Analysis::new("firewall", Risk::Medium, trf!(
            "Add a firewall rule {} chain {}",
            "Añadir una regla del cortafuegos {} la cadena {}",
            pos,
            chain
        ));
        describe_rule(&mut a, &p);
        if matches!(target.as_str(), "DROP" | "REJECT") {
            a.raise(Risk::High);
            let src = p.value("-s", "--source").unwrap_or("");
            let dport = p.value("", "--dport").unwrap_or("");
            if let Some(s) = ctx.ssh() {
                let hits_ssh = dport.is_empty() || dport == s.server_port.to_string() || dport == "ssh";
                let hits_me = src.is_empty() || src.starts_with(&s.client_ip) || src == "0.0.0.0/0";
                if (chain == "INPUT" || chain == "OUTPUT") && hits_ssh && hits_me {
                    ctx.lockout_warning(&mut a);
                }
            }
        }
    } else if has('N', "new-chain") || has('E', "rename-chain") {
        a = Analysis::new("firewall", Risk::Low, tr!("Create or rename a firewall chain", "Crear o renombrar una cadena del cortafuegos"));
    } else if has('Z', "zero") {
        a = Analysis::new("firewall", Risk::Low, tr!("Reset the packet/byte counters of the firewall", "Poner a cero los contadores de paquetes/bytes del cortafuegos"));
        a.effect(1, Tone::Warn, tr!("traffic statistics are lost; rules are not changed", "se pierden las estadísticas de tráfico; las reglas no cambian"));
    } else {
        return Verdict::Unknown;
    }
    a.summary(tr!(
        "iptables changes apply instantly to live traffic and are lost on reboot unless saved (netfilter-persistent save / iptables-save).",
        "Los cambios de iptables se aplican al instante al tráfico real y se pierden al reiniciar salvo que se guarden (netfilter-persistent save / iptables-save)."
    ));
    if table != "filter" {
        a.summary(trf!("Table: {}", "Tabla: {}", table));
    }
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn describe_rule(a: &mut Analysis, p: &args::Parsed) {
    let mut parts = Vec::new();
    if let Some(v) = p.value("-p", "--protocol") {
        parts.push(trf!("protocol {}", "protocolo {}", v));
    }
    if let Some(v) = p.value("-s", "--source") {
        parts.push(trf!("from {}", "desde {}", v));
    }
    if let Some(v) = p.value("-d", "--destination") {
        parts.push(trf!("to {}", "hacia {}", v));
    }
    if let Some(v) = p.value("", "--dport") {
        parts.push(trf!("destination port {}", "puerto destino {}", v));
    }
    if let Some(v) = p.value("-i", "--in-interface") {
        parts.push(trf!("entering through {}", "entrando por {}", v));
    }
    let target = p.value("-j", "--jump").unwrap_or("?");
    let verb = match target {
        "ACCEPT" => tr!("will be ACCEPTED", "será ACEPTADO"),
        "DROP" => tr!("will be silently DROPPED", "será DESCARTADO en silencio"),
        "REJECT" => tr!("will be REJECTED", "será RECHAZADO"),
        "LOG" => tr!("will be LOGGED", "será REGISTRADO"),
        _ => "",
    };
    let who = if parts.is_empty() { tr!("ALL traffic", "TODO el tráfico").to_string() } else { trf!("traffic {}", "el tráfico {}", parts.join(", ")) };
    if verb.is_empty() {
        a.effect(1, Tone::Warn, trf!("{} → target {}", "{} → destino {}", who, target));
    } else {
        let tone = if target == "ACCEPT" { Tone::Warn } else { Tone::Bad };
        a.effect(1, tone, format!("{} {}", who, verb));
    }
}

fn restore(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "MTw", &["modprobe", "table", "wait"]);
    if p.has('t', "test") || p.has_long("help") || p.has_long("version") {
        return Verdict::Safe;
    }
    let noflush = p.has('n', "noflush");
    let src = p.operands.first().cloned().unwrap_or_else(|| tr!("standard input", "la entrada estándar").into());
    let mut a = Analysis::new("firewall", if noflush { Risk::High } else { Risk::Critical }, trf!(
        "Load a complete firewall ruleset from {}",
        "Cargar un conjunto completo de reglas del cortafuegos desde {}",
        src
    ));
    if noflush {
        a.effect(1, Tone::Warn, tr!("--noflush: the rules are added to the current ones", "--noflush: las reglas se añaden a las actuales"));
    } else {
        a.effect(1, Tone::Bad, tr!(
            "ALL current rules of each table in the file are REPLACED by the file content",
            "TODAS las reglas actuales de cada tabla del fichero se SUSTITUYEN por el contenido del fichero"
        ));
    }
    if let Some(f) = p.operands.first() {
        if let Ok(text) = std::fs::read_to_string(f) {
            let rules = text.lines().filter(|l| l.starts_with("-A ")).count();
            let tables: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix('*')).collect();
            a.effect(1, Tone::Normal, trf!(
                "file content: {} rules in tables {}",
                "contenido del fichero: {} reglas en las tablas {}",
                rules,
                tables.join(", ")
            ));
        } else {
            a.warn(trf!("The file {} cannot be read.", "El fichero {} no se puede leer.", f));
        }
    }
    a.tip(trf!("Validate it first with: {} --test <file>", "Valídalo antes con: {} --test <fichero>", ctx.name));
    ctx.lockout_warning(&mut a);
    Verdict::Risky(a)
}

fn nft(ctx: &Ctx) -> Verdict {
    let p = args::parse(&ctx.args, "fIDo", &["file", "includepath", "define", "optimize"]);
    if p.has('c', "check") || p.has('h', "help") || p.has('v', "version") || p.has_long("help") {
        return Verdict::Safe;
    }
    let words: Vec<&str> = p.operands.iter().flat_map(|o| o.split_whitespace()).collect();
    if let Some(f) = p.value("-f", "--file") {
        let mut a = Analysis::new("firewall", Risk::High, trf!("Load nftables rules from {}", "Cargar reglas de nftables desde {}", f));
        if let Ok(text) = std::fs::read_to_string(f) {
            if text.contains("flush ruleset") {
                a.raise(Risk::Critical);
                a.effect(1, Tone::Bad, tr!(
                    "the file starts with \"flush ruleset\": ALL current rules (also Docker / fail2ban ones) are replaced",
                    "el fichero contiene \"flush ruleset\": TODAS las reglas actuales (también las de Docker / fail2ban) se sustituyen"
                ));
            }
        }
        a.tip(trf!("Check it first with: nft -c -f {}", "Compruébalo antes con: nft -c -f {}", f));
        ctx.lockout_warning(&mut a);
        return Verdict::Risky(a);
    }
    let Some(verb) = words.first().copied() else { return Verdict::Safe };
    match verb {
        "list" | "monitor" | "describe" | "-h" => Verdict::Safe,
        "flush" => {
            let what = words[1..].join(" ");
            let mut a = Analysis::new("firewall", Risk::Critical, trf!("nftables: flush {}", "nftables: vaciar {}", what));
            if words.get(1) == Some(&"ruleset") {
                a.effect(1, Tone::Bad, tr!(
                    "ALL tables, chains and rules are removed: the host will have NO firewall (Docker, libvirt and fail2ban rules included)",
                    "Se eliminan TODAS las tablas, cadenas y reglas: el equipo quedará SIN cortafuegos (incluidas las reglas de Docker, libvirt y fail2ban)"
                ));
            } else {
                a.effect(1, Tone::Bad, tr!("every rule of that object is removed", "se eliminan todas las reglas de ese objeto"));
            }
            ctx.lockout_warning(&mut a);
            Verdict::Risky(a)
        }
        "delete" | "destroy" => {
            let mut a = Analysis::new("firewall", Risk::High, trf!("nftables: delete {}", "nftables: borrar {}", words[1..].join(" ")));
            a.effect(1, Tone::Bad, tr!("the object and the rules it contains disappear immediately", "el objeto y sus reglas desaparecen de inmediato"));
            ctx.lockout_warning(&mut a);
            Verdict::Risky(a)
        }
        "add" | "insert" | "create" | "replace" | "reset" | "rename" => {
            let mut a = Analysis::new("firewall", Risk::Medium, trf!("nftables: {}", "nftables: {}", words.join(" ")));
            a.effect(1, Tone::Warn, tr!("the live packet filtering changes immediately", "el filtrado de paquetes cambia de inmediato"));
            if words.iter().any(|w| *w == "drop" || *w == "reject") {
                a.raise(Risk::High);
                ctx.lockout_warning(&mut a);
            }
            Verdict::Risky(a)
        }
        _ => Verdict::Unknown,
    }
}

fn ufw(ctx: &Ctx) -> Verdict {
    let ops: Vec<&str> = ctx.args.iter().filter(|a| !a.starts_with('-')).map(|s| s.as_str()).collect();
    let dry = ctx.args.iter().any(|a| a == "--dry-run");
    let Some(verb) = ops.first().copied() else { return Verdict::Safe };
    if dry || matches!(verb, "status" | "show" | "version" | "help" | "app") && !(verb == "app" && ops.get(1) == Some(&"update")) {
        return Verdict::Safe;
    }
    let rest = ops[1..].join(" ");
    let mut a = match verb {
        "enable" => {
            let mut a = Analysis::new("firewall", Risk::High, tr!("Enable the UFW firewall (and at boot)", "Activar el cortafuegos UFW (también al arrancar)"));
            a.effect(1, Tone::Warn, tr!(
                "the default incoming policy (usually DENY) starts applying to all connections",
                "la política de entrada por defecto (normalmente DENY) empieza a aplicarse a todas las conexiones"
            ));
            if let Some(s) = ctx.ssh() {
                a.raise(Risk::Critical);
                a.warn(trf!(
                    "You are connected through SSH (port {}). If there is no \"allow {}/tcp\" (or \"allow OpenSSH\") rule you will be LOCKED OUT.",
                    "Estás conectado por SSH (puerto {}). Si no existe una regla \"allow {}/tcp\" (o \"allow OpenSSH\") te quedarás SIN ACCESO.",
                    s.server_port,
                    s.server_port
                ));
                a.tip(trf!("Run first: sudo ufw allow {}/tcp", "Ejecuta antes: sudo ufw allow {}/tcp", s.server_port));
            }
            a
        }
        "disable" => {
            let mut a = Analysis::new("firewall", Risk::High, tr!("Disable the UFW firewall", "Desactivar el cortafuegos UFW"));
            a.effect(1, Tone::Bad, tr!(
                "all UFW rules stop applying: every listening service becomes reachable from the network",
                "todas las reglas de UFW dejan de aplicarse: todos los servicios a la escucha quedan accesibles desde la red"
            ));
            a
        }
        "reset" => {
            let mut a = Analysis::new("firewall", Risk::Critical, tr!("Reset UFW to its installation defaults", "Restablecer UFW a los valores de instalación"));
            a.effect(1, Tone::Bad, tr!("UFW is disabled and ALL your rules are deleted (a backup copy is kept in /etc/ufw/*.<date>)", "UFW se desactiva y se borran TODAS tus reglas (se guarda copia en /etc/ufw/*.<fecha>)"));
            a
        }
        "deny" | "reject" => {
            let mut a = Analysis::new("firewall", Risk::High, trf!("Block traffic: ufw {} {}", "Bloquear tráfico: ufw {} {}", verb, rest));
            a.effect(1, Tone::Bad, trf!("matching connections will be {}", "las conexiones que coincidan serán {}", if verb == "deny" { tr!("dropped", "descartadas") } else { tr!("rejected", "rechazadas") }));
            if let Some(s) = ctx.ssh() {
                let port = s.server_port.to_string();
                if rest.contains(&port) || rest.to_lowercase().contains("ssh") || rest.contains(&s.client_ip) || ops.len() <= 2 && ops.get(1).map(|o| o.starts_with("from")).unwrap_or(false) {
                    ctx.lockout_warning(&mut a);
                }
            }
            a
        }
        "allow" | "limit" => {
            let mut a = Analysis::new("firewall", Risk::Medium, trf!("Open access: ufw {} {}", "Abrir acceso: ufw {} {}", verb, rest));
            a.effect(1, Tone::Warn, tr!(
                "the matching port/service becomes reachable from the network (increases the attack surface)",
                "el puerto/servicio indicado queda accesible desde la red (aumenta la superficie de ataque)"
            ));
            a
        }
        "delete" => {
            let mut a = Analysis::new("firewall", Risk::High, trf!("Delete the UFW rule: {}", "Borrar la regla de UFW: {}", rest));
            a.effect(1, Tone::Bad, tr!("the traffic that rule controlled will follow the default policy", "el tráfico que controlaba esa regla seguirá la política por defecto"));
            ctx.lockout_warning(&mut a);
            a
        }
        "default" => {
            let mut a = Analysis::new("firewall", Risk::High, trf!("Change the UFW default policy: {}", "Cambiar la política por defecto de UFW: {}", rest));
            if rest.contains("deny") || rest.contains("reject") {
                a.effect(1, Tone::Bad, tr!("every connection not explicitly allowed will be blocked", "se bloqueará toda conexión no permitida explícitamente"));
                ctx.lockout_warning(&mut a);
            } else {
                a.effect(1, Tone::Bad, tr!("every connection not explicitly denied will be allowed", "se permitirá toda conexión no denegada explícitamente"));
            }
            a
        }
        "reload" | "route" | "insert" | "prepend" | "logging" => {
            let mut a = Analysis::new("firewall", Risk::Medium, trf!("UFW: {} {}", "UFW: {} {}", verb, rest));
            a.effect(1, Tone::Warn, tr!("the firewall configuration changes", "la configuración del cortafuegos cambia"));
            a
        }
        _ => return Verdict::Unknown,
    };
    a.summary(tr!(
        "UFW (Uncomplicated Firewall) controls which connections are accepted by this machine. Changes are persistent.",
        "UFW (Uncomplicated Firewall) controla qué conexiones acepta esta máquina. Los cambios son persistentes."
    ));
    a.tip(tr!("Preview it with --dry-run (e.g. sudo ufw --dry-run enable).", "Previsualízalo con --dry-run (p. ej. sudo ufw --dry-run enable)."));
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn firewalld(ctx: &Ctx) -> Verdict {
    let mut changes = Vec::new();
    let mut permanent = false;
    for a in &ctx.args {
        let opt = a.split('=').next().unwrap_or(a);
        if opt == "--permanent" {
            permanent = true;
            continue;
        }
        let ro = opt.starts_with("--list")
            || opt.starts_with("--get")
            || opt.starts_with("--query")
            || opt.starts_with("--info")
            || matches!(opt, "--state" | "--help" | "-h" | "--version" | "-V" | "--check-config" | "--zone" | "--policy");
        if a.starts_with("--") && !ro {
            changes.push(a.clone());
        }
    }
    if changes.is_empty() {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("firewall", Risk::Medium, trf!("firewalld: {}", "firewalld: {}", changes.join(" ")));
    for c in &changes {
        let opt = c.split('=').next().unwrap_or(c);
        match opt {
            "--panic-on" => {
                a.raise(Risk::Critical);
                a.effect(1, Tone::Bad, tr!("PANIC MODE: ALL network traffic (incoming and outgoing) is dropped instantly", "MODO PÁNICO: se descarta al instante TODO el tráfico de red (entrante y saliente)"));
                ctx.lockout_warning(&mut a);
            }
            "--reload" | "--complete-reload" => {
                a.raise(Risk::Medium);
                a.effect(1, Tone::Warn, tr!("runtime-only changes are discarded and the permanent configuration is loaded", "los cambios solo en tiempo de ejecución se descartan y se carga la configuración permanente"));
            }
            o if o.starts_with("--remove") => {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, trf!("removes {}: that traffic will no longer be allowed", "elimina {}: ese tráfico dejará de estar permitido", c));
                ctx.lockout_warning(&mut a);
            }
            o if o.starts_with("--add") => {
                a.effect(1, Tone::Warn, trf!("adds {}", "añade {}", c));
            }
            "--set-default-zone" | "--change-interface" | "--change-zone" | "--set-target" => {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, trf!("{}: the set of allowed services may change for whole interfaces", "{}: el conjunto de servicios permitidos puede cambiar para interfaces completas", c));
                ctx.lockout_warning(&mut a);
            }
            _ => {
                a.effect(1, Tone::Warn, c.clone());
            }
        }
    }
    a.summary(if permanent {
        tr!("--permanent: saved to disk, applied after the next reload.", "--permanent: se guarda en disco y se aplica tras el próximo reload.")
    } else {
        tr!("Runtime change: applies immediately and is lost on reload/reboot.", "Cambio en tiempo de ejecución: se aplica al instante y se pierde al recargar/reiniciar.")
    });
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}
