//! Network analyzer: ip, ifconfig, ifup/ifdown, nmcli, netplan, route,
//! dhclient, hostname/hostnamectl, wg-quick, resolvectl.

use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::util;
use crate::{tr, trf};

pub fn analyze(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "ip" => ip(ctx),
        "ifconfig" => ifconfig(ctx),
        "ifdown" | "ifup" => ifupdown(ctx),
        "nmcli" => nmcli(ctx),
        "netplan" => netplan(ctx),
        "route" => route(ctx),
        "dhclient" => dhclient(ctx),
        "hostname" | "hostnamectl" => hostname(ctx),
        "wg-quick" => wg(ctx),
        "resolvectl" => resolvectl(ctx),
        _ => Verdict::Unknown,
    }
}

fn ops(ctx: &Ctx) -> Vec<String> {
    ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect()
}

/// Adds the SSH warning when `iface` is the one carrying the SSH session
/// (or when the interface is unknown and we are on SSH).
fn iface_lockout(ctx: &Ctx, a: &mut Analysis, iface: Option<&str>) {
    let Some(_) = ctx.ssh() else { return };
    match (iface, ctx.ssh_iface()) {
        (Some(i), Some(s)) if i == s => {
            a.effect(1, Tone::Bad, trf!(
                "{} is the interface your SSH session uses right now",
                "{} es la interfaz que usa ahora mismo tu sesión SSH",
                i
            ));
            ctx.lockout_warning(a);
        }
        (Some(_), Some(_)) => {}
        _ => ctx.lockout_warning(a),
    }
}

fn iface_info(iface: &str) -> Option<String> {
    let out = util::probe("ip", &["-o", "-4", "addr", "show", "dev", iface])?;
    let addrs: Vec<String> = out
        .lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            w.iter().position(|x| *x == "inet").and_then(|i| w.get(i + 1)).map(|s| s.to_string())
        })
        .collect();
    if addrs.is_empty() {
        None
    } else {
        Some(addrs.join(", "))
    }
}

fn ip(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    // Skip global options such as "-4", "-br", "-n ns", "-c".
    let Some(obj) = o.first() else { return Verdict::Safe };
    let obj = obj.as_str();
    let cmd = o.get(1).map(|s| s.as_str()).unwrap_or("show");
    let ro = matches!(cmd, "show" | "list" | "ls" | "lst" | "get" | "help" | "monitor" | "save");
    if ro || matches!(obj, "help" | "monitor") {
        return Verdict::Safe;
    }
    let dev_of = |words: &[String]| -> Option<String> {
        words.iter().position(|w| w == "dev").and_then(|i| words.get(i + 1)).cloned()
    };
    let full = o.join(" ");
    let mut a;
    match (obj.chars().next().unwrap_or(' '), cmd) {
        // ip link set <dev> down|up|...
        ('l', "set") if "link".starts_with(obj) => {
            let dev = o.get(2).cloned().filter(|d| d != "dev").or_else(|| o.get(3).cloned()).unwrap_or_default();
            a = Analysis::new("network", Risk::Medium, trf!("Change the network interface {}", "Modificar la interfaz de red {}", dev));
            if o.iter().any(|w| w == "down") {
                a.raise(Risk::High);
                a.action = trf!("Bring DOWN the network interface {}", "DESACTIVAR la interfaz de red {}", dev);
                a.effect(1, Tone::Bad, trf!("{} stops sending/receiving traffic immediately", "{} deja de enviar/recibir tráfico de inmediato", dev));
                if let Some(addrs) = iface_info(&dev) {
                    a.effect(1, Tone::Bad, trf!("addresses that become unreachable: {}", "direcciones que quedarán inaccesibles: {}", addrs));
                }
                iface_lockout(ctx, &mut a, Some(&dev));
            } else if o.iter().any(|w| w == "up") {
                a.effect(1, Tone::Warn, trf!("{} starts carrying traffic", "{} empieza a transmitir tráfico", dev));
            } else {
                a.effect(1, Tone::Warn, trf!("parameters changed: {}", "parámetros cambiados: {}", o[3.min(o.len())..].join(" ")));
                if o.iter().any(|w| w == "mtu" || w == "address" || w == "name" || w == "netns") {
                    a.raise(Risk::High);
                    iface_lockout(ctx, &mut a, Some(&dev));
                }
            }
        }
        ('l', "delete" | "del") if "link".starts_with(obj) => {
            let dev = dev_of(&o).or_else(|| o.get(2).cloned()).unwrap_or_default();
            a = Analysis::new("network", Risk::High, trf!("Delete the network interface {}", "Eliminar la interfaz de red {}", dev));
            a.effect(1, Tone::Bad, tr!("the (virtual) interface and its configuration disappear", "la interfaz (virtual) y su configuración desaparecen"));
            iface_lockout(ctx, &mut a, Some(&dev));
        }
        ('a', c) if "address".starts_with(obj) || obj == "addr" => {
            let dev = dev_of(&o);
            match c {
                "del" | "delete" | "flush" => {
                    a = Analysis::new("network", Risk::High, if c == "flush" {
                        trf!("Remove ALL IP addresses of {}", "Eliminar TODAS las direcciones IP de {}", dev.clone().unwrap_or_default())
                    } else {
                        trf!("Remove the IP address {} from {}", "Eliminar la dirección IP {} de {}", o.get(2).cloned().unwrap_or_default(), dev.clone().unwrap_or_default())
                    });
                    a.effect(1, Tone::Bad, tr!("services listening on that address become unreachable", "los servicios que escuchan en esa dirección quedan inaccesibles"));
                    if let Some(s) = ctx.ssh() {
                        if full.contains(&s.server_ip) || c == "flush" {
                            a.raise(Risk::Critical);
                            ctx.lockout_warning(&mut a);
                        } else {
                            iface_lockout(ctx, &mut a, dev.as_deref());
                        }
                    }
                }
                "add" | "change" | "replace" => {
                    a = Analysis::new("network", Risk::Medium, trf!("Add / change an IP address: {}", "Añadir / cambiar una dirección IP: {}", full));
                    a.effect(1, Tone::Warn, tr!("a duplicated address on the LAN can break connectivity of other hosts", "una dirección duplicada en la red puede romper la conectividad de otros equipos"));
                }
                _ => return Verdict::Unknown,
            }
        }
        ('r', c) if "route".starts_with(obj) => {
            let is_default = o.iter().any(|w| w == "default" || w == "0.0.0.0/0");
            match c {
                "del" | "delete" | "flush" => {
                    a = Analysis::new("network", Risk::High, trf!("Remove routes: {}", "Eliminar rutas: {}", full));
                    if is_default || c == "flush" {
                        a.raise(Risk::Critical);
                        a.effect(1, Tone::Bad, tr!("the default gateway is removed: the server loses Internet / remote access", "se elimina la puerta de enlace por defecto: el servidor pierde Internet / acceso remoto"));
                    } else {
                        a.effect(1, Tone::Bad, tr!("destinations of that route become unreachable", "los destinos de esa ruta quedan inaccesibles"));
                    }
                    ctx.lockout_warning(&mut a);
                }
                "add" | "change" | "replace" | "append" => {
                    a = Analysis::new("network", Risk::Medium, trf!("Change the routing table: {}", "Cambiar la tabla de rutas: {}", full));
                    if is_default {
                        a.raise(Risk::High);
                        a.effect(1, Tone::Bad, tr!("all outgoing traffic will follow the new gateway", "todo el tráfico saliente seguirá la nueva puerta de enlace"));
                        ctx.lockout_warning(&mut a);
                    }
                }
                _ => return Verdict::Unknown,
            }
        }
        ('n', c) if obj == "netns" && matches!(c, "del" | "delete") => {
            a = Analysis::new("network", Risk::High, trf!("Delete the network namespace {}", "Eliminar el espacio de nombres de red {}", o.get(2).cloned().unwrap_or_default()));
            a.effect(1, Tone::Bad, tr!("processes inside lose their network (containers / VPNs)", "los procesos dentro pierden su red (contenedores / VPN)"));
        }
        _ => {
            if matches!(cmd, "del" | "delete" | "flush" | "set" | "add" | "change" | "replace") {
                a = Analysis::new("network", Risk::Medium, trf!("Network change: ip {}", "Cambio de red: ip {}", full));
                a.effect(1, Tone::Warn, tr!("the network configuration changes immediately", "la configuración de red cambia de inmediato"));
            } else {
                return Verdict::Safe;
            }
        }
    }
    a.summary(tr!(
        "Changes made with `ip` apply instantly and are not persistent: they are lost on reboot (persistent config lives in netplan / NetworkManager / /etc/network/interfaces).",
        "Los cambios hechos con `ip` se aplican al instante y no son persistentes: se pierden al reiniciar (la configuración persistente está en netplan / NetworkManager / /etc/network/interfaces)."
    ));
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn ifconfig(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    if o.len() < 2 {
        return Verdict::Safe;
    }
    let dev = &o[0];
    let mut a = Analysis::new("network", Risk::Medium, trf!("Change the network interface {}: {}", "Modificar la interfaz de red {}: {}", dev, o[1..].join(" ")));
    if o.iter().any(|w| w == "down") {
        a.raise(Risk::High);
        a.action = trf!("Bring DOWN the network interface {}", "DESACTIVAR la interfaz de red {}", dev);
        a.effect(1, Tone::Bad, trf!("{} stops carrying traffic immediately", "{} deja de transmitir tráfico de inmediato", dev));
    } else {
        a.effect(1, Tone::Warn, tr!("the interface address/parameters change immediately", "la dirección/parámetros de la interfaz cambian de inmediato"));
    }
    iface_lockout(ctx, &mut a, Some(dev));
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn ifupdown(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    let all = ctx.args.iter().any(|a| a == "-a" || a == "--all");
    if o.is_empty() && !all || ctx.args.iter().any(|a| a == "--no-act" || a == "-n") {
        return Verdict::Safe;
    }
    let target = if all { tr!("ALL interfaces", "TODAS las interfaces").to_string() } else { o.join(", ") };
    let down = ctx.name == "ifdown";
    let mut a = Analysis::new("network", if down { Risk::High } else { Risk::Medium }, if down {
        trf!("Bring down {}", "Desactivar {}", target)
    } else {
        trf!("Bring up {}", "Activar {}", target)
    });
    if down {
        a.effect(1, Tone::Bad, tr!("the interfaces are deconfigured (addresses and routes removed)", "las interfaces se desconfiguran (se eliminan direcciones y rutas)"));
        if all {
            ctx.lockout_warning(&mut a);
        } else {
            for i in &o {
                iface_lockout(ctx, &mut a, Some(i));
            }
        }
    } else {
        a.effect(1, Tone::Warn, tr!("the interface is configured from /etc/network/interfaces", "la interfaz se configura según /etc/network/interfaces"));
    }
    a.tip(trf!("Preview with: {} --no-act {}", "Previsualiza con: {} --no-act {}", ctx.name, o.join(" ")));
    Verdict::Risky(a)
}

fn nmcli(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    let w = |i: usize| o.get(i).map(|s| s.as_str()).unwrap_or("");
    let obj = w(0);
    let cmd = w(1);
    let risky = match obj.chars().next() {
        Some('n') if "networking".starts_with(obj) => cmd == "off",
        Some('r') if "radio".starts_with(obj) => w(2) == "off" || cmd == "off",
        Some('c') if "connection".starts_with(obj) => matches!(cmd, "down" | "delete" | "modify" | "up" | "reload" | "add" | "edit"),
        Some('d') if "device".starts_with(obj) => matches!(cmd, "disconnect" | "down" | "delete" | "set" | "modify" | "reapply" | "connect" | "up"),
        Some('g') if "general".starts_with(obj) => matches!(cmd, "hostname" | "logging") && o.len() > 2,
        _ => false,
    };
    if !risky {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("network", Risk::Medium, trf!("NetworkManager: {}", "NetworkManager: {}", o.join(" ")));
    let cut = matches!(cmd, "down" | "delete" | "disconnect" | "off") || w(2) == "off";
    if cut {
        a.raise(Risk::High);
        a.effect(1, Tone::Bad, tr!("the affected connection/interface stops working immediately", "la conexión/interfaz afectada deja de funcionar de inmediato"));
        if obj.starts_with('n') {
            a.raise(Risk::Critical);
            a.effect(1, Tone::Bad, tr!("ALL networking managed by NetworkManager is disabled", "se desactiva TODA la red gestionada por NetworkManager"));
        }
        if cmd == "delete" {
            a.effect(1, Tone::Bad, tr!("the saved connection profile is deleted permanently", "el perfil de conexión guardado se borra de forma permanente"));
        }
        ctx.lockout_warning(&mut a);
    } else {
        a.effect(1, Tone::Warn, tr!("the network configuration changes (may reconnect the interface)", "la configuración de red cambia (puede reconectar la interfaz)"));
        if matches!(cmd, "modify" | "up" | "reapply") {
            ctx.lockout_warning(&mut a);
        }
    }
    Verdict::Risky(a)
}

fn netplan(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    match o.first().map(|s| s.as_str()) {
        Some("apply") => {
            let mut a = Analysis::new("network", Risk::High, tr!("Apply the netplan network configuration", "Aplicar la configuración de red de netplan"));
            a.effect(1, Tone::Bad, tr!(
                "all interfaces are reconfigured from /etc/netplan/*.yaml; a mistake there leaves the server without network",
                "todas las interfaces se reconfiguran según /etc/netplan/*.yaml; un error ahí deja el servidor sin red"
            ));
            if let Ok(rd) = std::fs::read_dir("/etc/netplan") {
                let files: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                a.effect(2, Tone::Muted, trf!("files: {}", "ficheros: {}", files.join(", ")));
            }
            a.tip(tr!(
                "Use `sudo netplan try` instead: it reverts automatically after 120 s if you do not confirm.",
                "Usa `sudo netplan try` en su lugar: revierte automáticamente a los 120 s si no confirmas."
            ));
            ctx.lockout_warning(&mut a);
            Verdict::Risky(a)
        }
        Some("set") => {
            let mut a = Analysis::new("network", Risk::Medium, trf!("Change the netplan configuration: {}", "Cambiar la configuración de netplan: {}", o[1..].join(" ")));
            a.effect(1, Tone::Warn, tr!("the YAML files are modified (applied on next `netplan apply` or reboot)", "se modifican los ficheros YAML (se aplica en el próximo `netplan apply` o reinicio)"));
            Verdict::Risky(a)
        }
        _ => Verdict::Safe,
    }
}

fn route(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    let Some(cmd) = o.first().map(|s| s.as_str()) else { return Verdict::Safe };
    if !matches!(cmd, "add" | "del") {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("network", Risk::Medium, trf!("Change the routing table: route {}", "Cambiar la tabla de rutas: route {}", o.join(" ")));
    if o.iter().any(|w| w == "default") || cmd == "del" {
        a.raise(Risk::High);
        a.effect(1, Tone::Bad, tr!("traffic to the affected destinations may stop working", "el tráfico a los destinos afectados puede dejar de funcionar"));
        ctx.lockout_warning(&mut a);
    }
    Verdict::Risky(a)
}

fn dhclient(ctx: &Ctx) -> Verdict {
    let release = ctx.args.iter().any(|a| a == "-r" || a == "-x");
    if !release {
        return Verdict::Safe;
    }
    let o = ops(ctx);
    let mut a = Analysis::new("network", Risk::High, trf!("Release the DHCP lease of {}", "Liberar la concesión DHCP de {}", if o.is_empty() { "*".into() } else { o.join(", ") }));
    a.effect(1, Tone::Bad, tr!("the interface loses its IP address", "la interfaz pierde su dirección IP"));
    iface_lockout(ctx, &mut a, o.first().map(|s| s.as_str()));
    Verdict::Risky(a)
}

fn hostname(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    let new = if ctx.name == "hostnamectl" {
        if o.first().map(|s| s == "set-hostname" || s == "hostname").unwrap_or(false) {
            o.get(1).cloned()
        } else {
            None
        }
    } else if ctx.args.iter().any(|a| a.starts_with('-')) {
        None
    } else {
        o.first().cloned()
    };
    let Some(new) = new else { return Verdict::Safe };
    let mut a = Analysis::new("network", Risk::Medium, trf!(
        "Rename this machine from \"{}\" to \"{}\"",
        "Renombrar esta máquina de \"{}\" a \"{}\"",
        util::hostname(),
        new
    ));
    a.effect(1, Tone::Warn, tr!(
        "services that rely on the hostname (mail, clusters, Kerberos, TLS certificates, monitoring) may misbehave",
        "los servicios que dependen del nombre (correo, clústeres, Kerberos, certificados TLS, monitorización) pueden fallar"
    ));
    a.tip(tr!("Remember to update /etc/hosts as well.", "Recuerda actualizar también /etc/hosts."));
    Verdict::Risky(a)
}

fn wg(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    if o.first().map(|s| s == "down").unwrap_or(false) {
        let mut a = Analysis::new("network", Risk::High, trf!("Bring down the WireGuard VPN {}", "Desactivar la VPN WireGuard {}", o.get(1).cloned().unwrap_or_default()));
        a.effect(1, Tone::Bad, tr!("every peer reachable through that tunnel becomes unreachable", "todos los equipos accesibles por ese túnel quedan inaccesibles"));
        iface_lockout(ctx, &mut a, o.get(1).map(|s| s.as_str()));
        return Verdict::Risky(a);
    }
    if o.first().map(|s| s == "up").unwrap_or(false) {
        let mut a = Analysis::new("network", Risk::Low, trf!("Bring up the WireGuard VPN {}", "Activar la VPN WireGuard {}", o.get(1).cloned().unwrap_or_default()));
        a.effect(1, Tone::Warn, tr!("routes (maybe the default route) change to go through the tunnel", "las rutas (quizá la ruta por defecto) cambian para ir por el túnel"));
        return Verdict::Risky(a);
    }
    Verdict::Safe
}

fn resolvectl(ctx: &Ctx) -> Verdict {
    let o = ops(ctx);
    let cmd = o.first().map(|s| s.as_str()).unwrap_or("");
    if matches!(cmd, "dns" | "domain" | "default-route" | "revert" | "flush-caches" | "llmnr" | "dnssec" | "dnsovertls") && (o.len() > 2 || cmd == "revert" || cmd == "flush-caches") {
        let mut a = Analysis::new("network", Risk::Low, trf!("Change DNS resolution: resolvectl {}", "Cambiar la resolución DNS: resolvectl {}", o.join(" ")));
        a.effect(1, Tone::Warn, tr!("name resolution of the whole system may change", "puede cambiar la resolución de nombres de todo el sistema"));
        return Verdict::Risky(a);
    }
    Verdict::Safe
}
