//! Services analyzer: systemctl, service, update-rc.d, journalctl (vacuum).

use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::util;
use crate::{tr, trf};

pub fn analyze(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "systemctl" => systemctl(ctx),
        "service" => service(ctx),
        "update-rc.d" => update_rc(ctx),
        "journalctl" => journalctl(ctx),
        _ => Verdict::Unknown,
    }
}

const POWER_VERBS: &[&str] = &["reboot", "poweroff", "halt", "kexec", "suspend", "hibernate", "hybrid-sleep", "rescue", "emergency", "soft-reboot"];

/// Facts about a unit, read with `systemctl show`.
struct UnitInfo {
    active: String,
    enabled: String,
    description: String,
    pid: String,
    since: String,
    required_by: Vec<String>,
}

fn unit_info(unit: &str, user: bool) -> Option<UnitInfo> {
    let mut args = vec!["show", "--no-pager", "-p", "ActiveState,SubState,UnitFileState,Description,MainPID,ActiveEnterTimestamp,RequiredBy,WantedBy,LoadState"];
    if user {
        args.insert(0, "--user");
    }
    args.push(unit);
    let out = util::probe("systemctl", &args)?;
    let get = |k: &str| out.lines().find_map(|l| l.strip_prefix(&format!("{}=", k))).unwrap_or("").to_string();
    if get("LoadState") == "not-found" {
        return None;
    }
    Some(UnitInfo {
        active: format!("{} ({})", get("ActiveState"), get("SubState")),
        enabled: get("UnitFileState"),
        description: get("Description"),
        pid: get("MainPID"),
        since: get("ActiveEnterTimestamp"),
        required_by: get("RequiredBy").split_whitespace().map(|s| s.to_string()).collect(),
    })
}

fn normalize_unit(u: &str) -> String {
    if u.contains('.') {
        u.to_string()
    } else {
        format!("{}.service", u)
    }
}

/// Is this service the SSH daemon we are connected through?
fn is_ssh_unit(unit: &str) -> bool {
    let b = unit.trim_end_matches(".service").trim_end_matches(".socket");
    b == "ssh" || b == "sshd" || b == "openssh-server"
}

fn is_network_unit(unit: &str) -> bool {
    let b = unit.trim_end_matches(".service");
    matches!(b, "networking" | "NetworkManager" | "systemd-networkd" | "network" | "wpa_supplicant")
}

fn is_firewall_unit(unit: &str) -> bool {
    let b = unit.trim_end_matches(".service");
    matches!(b, "ufw" | "firewalld" | "nftables" | "netfilter-persistent" | "iptables")
}

fn systemctl(ctx: &Ctx) -> Verdict {
    let user = ctx.args.iter().any(|a| a == "--user");
    let now = ctx.args.iter().any(|a| a == "--now");
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let Some(verb) = ops.first().map(|s| s.as_str()) else { return Verdict::Safe };
    let units: Vec<String> = ops[1..].iter().map(|u| normalize_unit(u)).collect();

    if POWER_VERBS.contains(&verb) {
        return super::misc::power_action(ctx, verb);
    }
    if matches!(verb, "isolate" | "default") {
        let mut a = Analysis::new("services", Risk::Critical, trf!("Switch the system to the target {}", "Cambiar el sistema al target {}", ops.get(1).cloned().unwrap_or_else(|| "default".into())));
        a.effect(1, Tone::Bad, tr!("every unit not required by that target is STOPPED (it may stop networking, SSH, databases...)", "se DETIENEN todas las unidades que ese target no necesite (puede parar la red, SSH, bases de datos...)"));
        ctx.lockout_warning(&mut a);
        return Verdict::Risky(a);
    }
    if verb == "daemon-reload" || verb == "daemon-reexec" {
        let mut a = Analysis::new("services", Risk::Low, trf!("systemctl {}", "systemctl {}", verb));
        a.effect(1, Tone::Warn, tr!("systemd reloads all unit files from disk; pending edits take effect", "systemd recarga todos los ficheros de unidad desde disco; se aplican las ediciones pendientes"));
        return Verdict::Risky(a);
    }
    let (risk, action, effect, stops) = match verb {
        "stop" => (Risk::Medium, tr!("Stop", "Detener"), tr!("the service stops now; its clients lose the connection", "el servicio se detiene ahora; sus clientes pierden la conexión"), true),
        "kill" => (Risk::High, tr!("Kill the processes of", "Matar los procesos de"), tr!("the processes receive a signal without a clean shutdown", "los procesos reciben una señal sin un apagado limpio"), true),
        "restart" | "try-restart" | "reload-or-restart" | "try-reload-or-restart" | "force-reload" => (Risk::Medium, tr!("Restart", "Reiniciar"), tr!("the service is stopped and started again: short outage, and it may NOT come back if its configuration is broken", "el servicio se detiene y vuelve a arrancar: breve corte, y puede NO volver si su configuración está rota"), true),
        "reload" => (Risk::Low, tr!("Reload", "Recargar"), tr!("the service re-reads its configuration; errors in it may affect it", "el servicio relee su configuración; un error en ella puede afectarlo"), false),
        "disable" => (Risk::Medium, tr!("Disable", "Deshabilitar"), tr!("it will NOT start automatically on the next boot", "NO arrancará automáticamente en el próximo arranque"), now),
        "mask" => (Risk::High, tr!("Mask", "Enmascarar"), tr!("it cannot be started at all (not even manually or as a dependency) until unmasked", "no podrá arrancarse de ninguna forma (ni manualmente ni como dependencia) hasta desenmascararlo"), now),
        "enable" | "unmask" | "start" | "reenable" | "preset" => (Risk::Low, match verb {
            "start" => tr!("Start", "Iniciar"),
            "unmask" => tr!("Unmask", "Desenmascarar"),
            _ => tr!("Enable", "Habilitar"),
        }, tr!("the service will run (now or at boot) and may open network ports", "el servicio se ejecutará (ahora o al arrancar) y puede abrir puertos de red"), false),
        "set-property" | "edit" | "revert" | "set-default" | "link" | "isolate" => (Risk::Medium, tr!("Modify", "Modificar"), tr!("the unit configuration changes", "la configuración de la unidad cambia"), false),
        _ => return Verdict::Safe,
    };
    if units.is_empty() {
        return Verdict::Safe;
    }
    let names: Vec<&str> = units.iter().map(|u| u.as_str()).collect();
    let mut a = Analysis::new("services", risk, format!("{} {}", action, names.join(", ")));
    a.summary(effect);
    if now && (verb == "disable" || verb == "mask") {
        a.summary(tr!("--now: it is also stopped immediately.", "--now: además se detiene de inmediato."));
    }
    if verb == "enable" && now {
        a.summary(tr!("--now: it is also started immediately.", "--now: además se inicia de inmediato."));
    }
    for unit in units.iter().take(6) {
        match unit_info(unit, user) {
            Some(info) => {
                let desc = if info.description.is_empty() { String::new() } else { format!(" — {}", info.description) };
                a.effect(1, Tone::Normal, format!("{}{}", unit, desc));
                let mut state = trf!("state: {} · boot: {}", "estado: {} · arranque: {}", info.active, if info.enabled.is_empty() { "-".into() } else { info.enabled.clone() });
                if info.pid != "0" && !info.pid.is_empty() {
                    state.push_str(&format!(" · PID {}", info.pid));
                }
                a.effect(2, Tone::Muted, state);
                if !info.since.is_empty() && info.active.starts_with("active") {
                    a.effect(2, Tone::Muted, trf!("running since {}", "en ejecución desde {}", info.since));
                }
                if stops && !info.required_by.is_empty() {
                    a.raise(Risk::High);
                    a.effect(2, Tone::Bad, trf!("units that REQUIRE it (will stop too): {}", "unidades que lo REQUIEREN (también se detendrán): {}", info.required_by.join(", ")));
                }
                if stops && !info.active.starts_with("active") {
                    a.effect(2, Tone::Good, tr!("it is not running right now", "ahora mismo no está en ejecución"));
                }
            }
            None => {
                a.effect(1, Tone::Muted, trf!("{}: unit not found", "{}: unidad no encontrada", unit));
            }
        }
        if ctx.cfg.is_critical_service(unit) && (stops || matches!(verb, "disable" | "mask")) {
            a.raise(Risk::High);
            a.warn(trf!(
                "{} is listed as a CRITICAL service in the bash-guard configuration.",
                "{} figura como servicio CRÍTICO en la configuración de bash-guard.",
                unit
            ));
        }
        if (stops || matches!(verb, "disable" | "mask")) && (is_ssh_unit(unit) || is_network_unit(unit)) {
            if is_ssh_unit(unit) && verb.contains("restart") {
                a.tip(tr!(
                    "Restarting sshd keeps existing sessions, but if its configuration is invalid it will not come back: check it first with `sudo sshd -t`.",
                    "Reiniciar sshd mantiene las sesiones abiertas, pero si su configuración es inválida no volverá: compruébala antes con `sudo sshd -t`."
                ));
            }
            if !(is_ssh_unit(unit) && verb.contains("restart")) {
                ctx.lockout_warning(&mut a);
            }
        }
        if is_firewall_unit(unit) && (stops || verb == "disable") {
            a.raise(Risk::High);
            a.effect(2, Tone::Bad, tr!("the firewall protection may be removed while it is stopped", "la protección del cortafuegos puede desaparecer mientras esté detenido"));
        }
    }
    if user {
        a.risk = a.risk.min(Risk::Medium);
        a.summary(tr!("--user: only affects your user services.", "--user: solo afecta a tus servicios de usuario."));
    } else {
        ctx.needs_root_note(&mut a);
    }
    Verdict::Risky(a)
}

fn service(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    if ops.len() < 2 {
        return Verdict::Safe;
    }
    let mut args = vec![ops[1].clone(), ops[0].clone()];
    args.extend(ops[2..].iter().cloned());
    if !matches!(ops[1].as_str(), "stop" | "restart" | "reload" | "force-reload" | "start" | "try-restart") {
        return Verdict::Safe;
    }
    let sub = super::Ctx::new(ctx.cfg, "systemctl", args, ctx.sudo, ctx.as_root);
    systemctl(&sub)
}

fn update_rc(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let (Some(svc), Some(verb)) = (ops.first(), ops.get(1)) else { return Verdict::Safe };
    if !matches!(verb.as_str(), "remove" | "disable") {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("services", Risk::Medium, trf!("{} the boot links of {}", "{} los enlaces de arranque de {}", if verb == "remove" { tr!("Remove", "Eliminar") } else { tr!("Disable", "Deshabilitar") }, svc));
    a.effect(1, Tone::Bad, tr!("the service will no longer start at boot", "el servicio dejará de iniciarse al arrancar"));
    Verdict::Risky(a)
}

fn journalctl(ctx: &Ctx) -> Verdict {
    let vac: Vec<&String> = ctx.args.iter().filter(|a| a.starts_with("--vacuum") || *a == "--rotate" || *a == "--flush").collect();
    if vac.is_empty() || !ctx.args.iter().any(|a| a.starts_with("--vacuum")) {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("services", Risk::Medium, trf!("Delete old system logs ({})", "Borrar registros antiguos del sistema ({})", vac.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ")));
    if let Some(out) = util::probe("journalctl", &["--disk-usage"]) {
        a.effect(1, Tone::Normal, out);
    }
    a.effect(1, Tone::Bad, tr!("archived journal files beyond the limit are deleted permanently (lost for audits / incident analysis)", "los ficheros de diario archivados que superen el límite se borran para siempre (se pierden para auditorías / análisis de incidentes)"));
    Verdict::Risky(a)
}
