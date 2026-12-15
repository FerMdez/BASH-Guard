//! Package analyzer: apt, apt-get, aptitude, dpkg, snap, flatpak, pip,
//! do-release-upgrade. Uses `apt-get -s` to simulate the real transaction.

use super::{Analysis, Ctx, Risk, Tone, Verdict};
use crate::util::{self, fmt_count};
use crate::{tr, trf};

pub fn analyze(ctx: &Ctx) -> Verdict {
    match ctx.name.as_str() {
        "apt" | "apt-get" | "aptitude" => apt(ctx),
        "dpkg" => dpkg(ctx),
        "snap" => snap(ctx),
        "flatpak" => flatpak(ctx),
        "pip" | "pip3" => pip(ctx),
        "do-release-upgrade" => release_upgrade(ctx),
        _ => Verdict::Unknown,
    }
}

#[derive(Default, Debug)]
pub struct AptSim {
    pub install: Vec<String>,
    pub upgrade: Vec<String>,
    pub remove: Vec<String>,
    pub purge: Vec<String>,
    pub essential: Vec<String>,
}

/// Parses `apt-get -s` output ("Inst pkg [old] (new ...)", "Remv pkg [ver]", "Purg pkg").
pub fn parse_apt_sim(out: &str) -> AptSim {
    let mut s = AptSim::default();
    for line in out.lines() {
        let mut w = line.split_whitespace();
        let (Some(kind), Some(pkg)) = (w.next(), w.next()) else { continue };
        match kind {
            "Inst" => {
                if line.contains(" [") && line.find(" [").map(|i| i < line.find(" (").unwrap_or(usize::MAX)).unwrap_or(false) {
                    s.upgrade.push(pkg.to_string());
                } else {
                    s.install.push(pkg.to_string());
                }
            }
            "Remv" => s.remove.push(pkg.to_string()),
            "Purg" => s.purge.push(pkg.to_string()),
            _ => {}
        }
    }
    for l in out.lines() {
        if l.contains("WARNING: The following essential packages will be removed") {
            // the next indented lines list them
            let rest: Vec<&str> = out.split(l).nth(1).unwrap_or("").lines().skip(1).take_while(|x| x.starts_with(' ')).collect();
            for r in rest {
                for p in r.split_whitespace() {
                    s.essential.push(p.to_string());
                }
            }
        }
    }
    s
}

fn list_short(v: &[String], max: usize) -> String {
    if v.len() <= max {
        v.join(", ")
    } else {
        trf!("{} … (+{} more)", "{} … (+{} más)", v[..max].join(", "), v.len() - max)
    }
}

fn apt(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    let simulate_flag = args.iter().any(|a| matches!(a.as_str(), "-s" | "--simulate" | "--just-print" | "--dry-run" | "--recon" | "--no-act"));
    if simulate_flag {
        return Verdict::Safe;
    }
    // Options with a value (-o X=Y, -c file, -t release) must not be taken as the subcommand.
    let mut ops = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if matches!(a.as_str(), "-o" | "-c" | "-t" | "--option" | "--config-file" | "--target-release" | "--host-architecture" | "-a") {
            i += 2;
            continue;
        }
        if !a.starts_with('-') {
            ops.push(a.clone());
        }
        i += 1;
    }
    let Some(sub) = ops.first().map(|s| s.as_str()) else { return Verdict::Safe };
    let pkgs: Vec<String> = ops[1..].to_vec();
    let yes = args.iter().any(|a| matches!(a.as_str(), "-y" | "--yes" | "--assume-yes" | "-qy" | "-yq"));

    let (mut a, sim_cmd): (Analysis, Option<&str>) = match sub {
        "remove" | "purge" | "autoremove" | "autopurge" => {
            let purge = sub.contains("purge") || args.iter().any(|x| x == "--purge");
            let what = if sub.starts_with("auto") {
                tr!("packages that are no longer needed", "los paquetes que ya no se necesitan").to_string()
            } else {
                list_short(&pkgs, 6)
            };
            let mut a = Analysis::new("packages", Risk::Medium, if purge {
                trf!("Uninstall and PURGE {}", "Desinstalar y PURGAR {}", what)
            } else {
                trf!("Uninstall {}", "Desinstalar {}", what)
            });
            if purge {
                a.summary(tr!(
                    "purge also deletes the configuration files of the packages (in /etc).",
                    "purge también borra los ficheros de configuración de los paquetes (en /etc)."
                ));
            } else {
                a.summary(tr!(
                    "remove uninstalls the programs but keeps their configuration files.",
                    "remove desinstala los programas pero conserva sus ficheros de configuración."
                ));
            }
            (a, Some(sub))
        }
        "install" | "reinstall" => {
            let mut a = Analysis::new("packages", Risk::Low, trf!("Install {}", "Instalar {}", list_short(&pkgs, 6)));
            a.summary(tr!(
                "New software is installed; its dependencies may be installed, upgraded or even removed, and services may be started automatically.",
                "Se instala software nuevo; sus dependencias pueden instalarse, actualizarse o incluso eliminarse, y se pueden iniciar servicios automáticamente."
            ));
            if pkgs.iter().any(|p| p.ends_with(".deb")) {
                a.raise(Risk::Medium);
                a.warn(tr!(
                    "Installing a local .deb file: its maintainer scripts run as root. Make sure it comes from a trusted source.",
                    "Se instala un fichero .deb local: sus scripts se ejecutan como root. Asegúrate de que procede de una fuente de confianza."
                ));
            }
            (a, Some(sub))
        }
        "upgrade" | "full-upgrade" | "dist-upgrade" | "safe-upgrade" => {
            let a = Analysis::new("packages", Risk::Medium, if sub == "upgrade" || sub == "safe-upgrade" {
                tr!("Upgrade the installed packages", "Actualizar los paquetes instalados").to_string()
            } else {
                trf!("Full system upgrade ({})", "Actualización completa del sistema ({})", sub)
            });
            (a, Some(sub))
        }
        "update" => return Verdict::Safe,
        "clean" | "autoclean" => {
            let mut a = Analysis::new("packages", Risk::Low, tr!("Delete the downloaded package cache", "Borrar la caché de paquetes descargados"));
            a.effect(1, Tone::Warn, tr!("files in /var/cache/apt/archives are deleted (they can be downloaded again)", "se borran los ficheros de /var/cache/apt/archives (se pueden volver a descargar)"));
            (a, None)
        }
        "edit-sources" | "add-repository" => {
            let mut a = Analysis::new("packages", Risk::Medium, tr!("Change the package sources", "Cambiar los orígenes de paquetes"));
            a.effect(1, Tone::Warn, tr!("the repositories trusted by APT change", "cambian los repositorios en los que confía APT"));
            (a, None)
        }
        _ => return Verdict::Safe,
    };

    if let Some(sim) = sim_cmd {
        let sim_sub = match sim {
            "autopurge" => "autoremove",
            "reinstall" => "install",
            "safe-upgrade" => "upgrade",
            s => s,
        };
        let mut sargs: Vec<String> = vec!["-s".into(), "-q".into(), sim_sub.into()];
        if sim == "autopurge" || sim == "purge" || args.iter().any(|x| x == "--purge") {
            sargs.push("--purge".into());
        }
        if sim == "reinstall" {
            sargs.push("--reinstall".into());
        }
        if args.iter().any(|x| x == "--no-install-recommends") {
            sargs.push("--no-install-recommends".into());
        }
        sargs.extend(pkgs.iter().cloned());
        let sref: Vec<&str> = sargs.iter().map(|s| s.as_str()).collect();
        match util::run_cmd("apt-get", &sref, 15_000) {
            Some(out) if out.code == 0 => {
                let s = parse_apt_sim(&out.stdout);
                let removed: Vec<String> = s.remove.iter().chain(s.purge.iter()).cloned().collect();
                if s.install.is_empty() && s.upgrade.is_empty() && removed.is_empty() {
                    a.effect(1, Tone::Good, tr!("Simulation: nothing would change.", "Simulación: no cambiaría nada."));
                    a.risk = Risk::Low;
                    return Verdict::Safe;
                }
                if !s.install.is_empty() {
                    a.effect(1, Tone::Warn, trf!("{} NEW packages: {}", "{} paquetes NUEVOS: {}", fmt_count(s.install.len() as u64), list_short(&s.install, 8)));
                }
                if !s.upgrade.is_empty() {
                    a.effect(1, Tone::Warn, trf!("{} packages UPGRADED: {}", "{} paquetes ACTUALIZADOS: {}", fmt_count(s.upgrade.len() as u64), list_short(&s.upgrade, 8)));
                    if s.upgrade.iter().any(|p| p.starts_with("linux-image") || p.starts_with("libc6") || p == "systemd" || p.starts_with("openssh")) {
                        a.raise(Risk::High);
                        a.warn(tr!(
                            "The upgrade includes the kernel, libc, systemd or OpenSSH: services will restart and a reboot may be required.",
                            "La actualización incluye el kernel, libc, systemd u OpenSSH: se reiniciarán servicios y puede requerir reiniciar el equipo."
                        ));
                    }
                }
                if !removed.is_empty() {
                    a.raise(Risk::High);
                    a.effect(1, Tone::Bad, trf!("{} packages REMOVED: {}", "{} paquetes ELIMINADOS: {}", fmt_count(removed.len() as u64), list_short(&removed, 10)));
                    let asked: Vec<&String> = removed.iter().filter(|r| !pkgs.iter().any(|p| p.trim_end_matches('*') == r.as_str())).collect();
                    if !pkgs.is_empty() && !asked.is_empty() && sub != "autoremove" {
                        a.warn(trf!(
                            "Besides what you asked for, {} other packages that depend on it will be removed too.",
                            "Además de lo que has pedido, se eliminarán otros {} paquetes que dependen de ello.",
                            asked.len()
                        ));
                    }
                    let crit: Vec<&String> = removed.iter().filter(|r| ctx.cfg.is_essential_package(r)).collect();
                    if !crit.is_empty() || !s.essential.is_empty() {
                        a.raise(Risk::Critical);
                        let names: Vec<String> = crit.iter().map(|s| s.to_string()).chain(s.essential.iter().cloned()).collect();
                        a.warn(trf!(
                            "ESSENTIAL packages would be removed ({}). The system may stop booting, lose network or remote access.",
                            "Se eliminarían paquetes ESENCIALES ({}). El sistema puede dejar de arrancar, perder la red o el acceso remoto.",
                            names.join(", ")
                        ));
                    }
                    if removed.iter().any(|r| r.starts_with("openssh-server")) && ctx.ssh().is_some() {
                        ctx.lockout_warning(&mut a);
                    }
                }
                if s.upgrade.len() + s.install.len() + removed.len() > 50 {
                    a.raise(Risk::High);
                }
            }
            Some(out) => {
                let msg = out.stderr.lines().chain(out.stdout.lines()).find(|l| l.starts_with("E:")).unwrap_or("").to_string();
                a.effect(1, Tone::Muted, trf!("Simulation failed: {}", "La simulación falló: {}", msg));
            }
            None => {
                a.effect(1, Tone::Muted, tr!("(could not simulate: apt-get not available or too slow)", "(no se pudo simular: apt-get no disponible o demasiado lento)"));
            }
        }
        let shown: Vec<String> = std::iter::once("apt-get -s".to_string()).chain(sargs[2..].iter().cloned()).collect();
        a.tip(trf!("Simulated with: {}", "Simulado con: {}", shown.join(" ")));
    }
    if yes {
        a.summary(tr!("-y: APT will not ask for its own confirmation.", "-y: APT no pedirá su propia confirmación."));
    }
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn dpkg(ctx: &Ctx) -> Verdict {
    let args = &ctx.args;
    if args.iter().any(|a| a == "--dry-run" || a == "--no-act" || a == "--simulate") {
        return Verdict::Safe;
    }
    let find = |shorts: &[&str], longs: &[&str]| args.iter().any(|a| shorts.contains(&a.as_str()) || longs.iter().any(|l| a == l));
    let ops: Vec<String> = args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let force = args.iter().filter(|a| a.starts_with("--force-")).cloned().collect::<Vec<_>>();
    let mut a = if find(&["-r", "-P"], &["--remove", "--purge"]) {
        let purge = find(&["-P"], &["--purge"]);
        let mut a = Analysis::new("packages", Risk::High, if purge {
            trf!("Purge the packages {} with dpkg", "Purgar los paquetes {} con dpkg", list_short(&ops, 6))
        } else {
            trf!("Remove the packages {} with dpkg", "Eliminar los paquetes {} con dpkg", list_short(&ops, 6))
        });
        a.summary(tr!(
            "dpkg works at low level: it does not resolve dependencies and can leave the system with broken packages.",
            "dpkg trabaja a bajo nivel: no resuelve dependencias y puede dejar el sistema con paquetes rotos."
        ));
        let crit: Vec<&String> = ops.iter().filter(|p| ctx.cfg.is_essential_package(p)).collect();
        if !crit.is_empty() {
            a.raise(Risk::Critical);
            a.warn(trf!(
                "ESSENTIAL packages: {}. Removing them can break the system.",
                "Paquetes ESENCIALES: {}. Eliminarlos puede romper el sistema.",
                crit.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        for p in ops.iter().take(5) {
            if let Some(out) = util::probe("dpkg-query", &["-W", "-f=${Package} ${Version} ${Installed-Size}\n", p]) {
                for l in out.lines() {
                    let f: Vec<&str> = l.split_whitespace().collect();
                    if f.len() == 3 {
                        let kb: u64 = f[2].parse().unwrap_or(0);
                        a.effect(1, Tone::Bad, trf!("{} {} ({}) will be removed", "{} {} ({}) se eliminará", f[0], f[1], util::human_size(kb * 1024)));
                    }
                }
            }
        }
        a
    } else if find(&["-i"], &["--install", "--unpack"]) {
        let mut a = Analysis::new("packages", Risk::Medium, trf!("Install the package files {}", "Instalar los ficheros de paquete {}", list_short(&ops, 4)));
        a.warn(tr!(
            "Local .deb files run maintainer scripts as root and dpkg does not install missing dependencies.",
            "Los .deb locales ejecutan scripts como root y dpkg no instala las dependencias que falten."
        ));
        a
    } else if find(&[], &["--configure"]) || find(&[], &["--set-selections", "--clear-selections", "--add-architecture", "--remove-architecture"]) {
        let mut a = Analysis::new("packages", Risk::Medium, trf!("dpkg: {}", "dpkg: {}", args.join(" ")));
        a.effect(1, Tone::Warn, tr!("the package database changes", "la base de datos de paquetes cambia"));
        a
    } else {
        return Verdict::Safe;
    };
    if !force.is_empty() {
        a.raise(Risk::High);
        a.warn(trf!(
            "Force options ({}) skip dpkg safety checks.",
            "Las opciones de forzado ({}) se saltan las comprobaciones de seguridad de dpkg.",
            force.join(" ")
        ));
    }
    ctx.needs_root_note(&mut a);
    Verdict::Risky(a)
}

fn snap(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let Some(sub) = ops.first().map(|s| s.as_str()) else { return Verdict::Safe };
    let rest = list_short(&ops[1..], 6);
    let a = match sub {
        "remove" => {
            let mut a = Analysis::new("packages", Risk::Medium, trf!("Remove the snaps {}", "Eliminar los snaps {}", rest));
            if ctx.args.iter().any(|x| x == "--purge") {
                a.effect(1, Tone::Bad, tr!("--purge: no automatic snapshot of the data is kept", "--purge: no se guarda instantánea automática de los datos"));
            } else {
                a.effect(1, Tone::Warn, tr!("the snap data is kept in an automatic snapshot for 31 days (snap saved)", "los datos del snap se guardan en una instantánea automática 31 días (snap saved)"));
            }
            a
        }
        "install" | "refresh" | "revert" | "disable" => Analysis::new("packages", Risk::Low, trf!("snap {} {}", "snap {} {}", sub, rest)),
        _ => return Verdict::Safe,
    };
    Verdict::Risky(a)
}

fn flatpak(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    match ops.first().map(|s| s.as_str()) {
        Some("uninstall" | "remove") => {
            let mut a = Analysis::new("packages", Risk::Medium, trf!("Uninstall the Flatpak apps {}", "Desinstalar las aplicaciones Flatpak {}", list_short(&ops[1..], 6)));
            if ctx.args.iter().any(|x| x == "--delete-data") {
                a.effect(1, Tone::Bad, tr!("--delete-data: the application data is deleted too", "--delete-data: también se borran los datos de la aplicación"));
            }
            if ctx.args.iter().any(|x| x == "--all") {
                a.raise(Risk::High);
                a.effect(1, Tone::Bad, tr!("--all: EVERY Flatpak app and runtime is removed", "--all: se eliminan TODAS las apps y runtimes Flatpak"));
            }
            Verdict::Risky(a)
        }
        _ => Verdict::Safe,
    }
}

fn pip(ctx: &Ctx) -> Verdict {
    let ops: Vec<String> = ctx.args.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    let sub = ops.first().map(|s| s.as_str()).unwrap_or("");
    if !matches!(sub, "install" | "uninstall") {
        return Verdict::Safe;
    }
    let user_or_venv = ctx.args.iter().any(|a| a == "--user" || a == "--target" || a == "-t" || a == "--prefix") || std::env::var_os("VIRTUAL_ENV").is_some();
    if user_or_venv && !ctx.as_root {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("packages", Risk::Medium, trf!("pip {} {} into the system Python", "pip {} {} en el Python del sistema", sub, list_short(&ops[1..], 6)));
    a.warn(tr!(
        "Installing or removing Python packages system-wide can break tools of the distribution that depend on them (apt, cloud-init, netplan...).",
        "Instalar o quitar paquetes de Python a nivel de sistema puede romper herramientas de la distribución que dependen de ellos (apt, cloud-init, netplan...)."
    ));
    if ctx.args.iter().any(|a| a == "--break-system-packages") {
        a.raise(Risk::High);
        a.warn(tr!("--break-system-packages explicitly disables the PEP 668 protection.", "--break-system-packages desactiva explícitamente la protección PEP 668."));
    }
    a.tip(tr!("Use a virtual environment (python3 -m venv) or pipx instead.", "Usa un entorno virtual (python3 -m venv) o pipx en su lugar."));
    Verdict::Risky(a)
}

fn release_upgrade(ctx: &Ctx) -> Verdict {
    if ctx.args.iter().any(|a| a == "-c" || a == "--check-dist-upgrade-only" || a == "-h" || a == "--help") {
        return Verdict::Safe;
    }
    let mut a = Analysis::new("packages", Risk::Critical, tr!("Upgrade the whole distribution to a new release", "Actualizar toda la distribución a una nueva versión"));
    a.effect(1, Tone::Bad, tr!(
        "hundreds of packages change, services are restarted, configuration files may be replaced and a reboot is required",
        "cambian cientos de paquetes, se reinician servicios, se pueden sustituir ficheros de configuración y será necesario reiniciar"
    ));
    a.tip(tr!("Make a full backup / snapshot first and use a screen/tmux session.", "Haz antes una copia / instantánea completa y usa una sesión screen/tmux."));
    if let Some(info) = util::probe("lsb_release", &["-ds"]) {
        a.effect(1, Tone::Muted, trf!("current release: {}", "versión actual: {}", info));
    }
    Verdict::Risky(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simulation() {
        let out = "NOTE: This is only a simulation!\nRemv nginx [1.24.0-2ubuntu7]\nRemv nginx-common [1.24.0-2ubuntu7]\nInst libfoo (1.2 Ubuntu:24.04/noble [amd64])\nInst bash [5.2-1] (5.2-2 Ubuntu:24.04/noble [amd64])\nPurg x\n";
        let s = parse_apt_sim(out);
        assert_eq!(s.remove, vec!["nginx", "nginx-common"]);
        assert_eq!(s.install, vec!["libfoo"]);
        assert_eq!(s.upgrade, vec!["bash"]);
        assert_eq!(s.purge, vec!["x"]);
    }
}
