<p align="center">
  <img src="https://raw.githubusercontent.com/FerMdez/BASH-Guard/master/media/logos/Emblema_Bash-Guard.png" alt="Logotipo de bash-guard" width="140">
</p>

# BASH-Guard — Wiki

> 🌐 **Idioma:** Español · [English](Home.md)

🌐 [Web oficial](https://bash-guard.fermdez.net/) · 📦 [Código fuente](https://github.com/FerMdez/BASH-Guard) ·
⬇️ [Releases](https://github.com/FerMdez/BASH-Guard/releases) · 💖 [Patrocinar](https://github.com/sponsors/FerMdez)

**BASH-Guard** es una red de seguridad para servidores en producción, NAS y cualquier máquina Linux
(Debian / Ubuntu) donde un comando tecleado por error puede tener consecuencias graves.

Cuando escribes en Bash un **comando crítico** (`rm`, cambios de cortafuegos o de red, desinstalar
paquetes, parar servicios, formatear discos, reiniciar, editar configuración crítica…) y pulsas
**ENTER**, el comando **no se ejecuta todavía**. bash-guard muestra antes una tarjeta con:

| Sección | Contenido |
|---|---|
| ▲ **Qué va a hacer** | Explicación clara de la acción y de las opciones usadas (`-r`, `-f`, `--purge`…) |
| ◉ **Simulación** | Qué pasaría *de verdad*: ficheros y tamaños que desaparecen, paquetes que APT quitaría, servicios que dependen del que paras, si tu sesión SSH puede cortarse… |
| ✖ **Advertencias** | Rutas protegidas, paquetes esenciales, puntos de montaje, procesos vitales… |
| ✦ **Consejos** | Alternativas más seguras (`netplan try`, `visudo`, `--dry-run`…) |
| ❓ **Confirmación** | `s/N` (por defecto **No**) y, para borrados, **`p` = Papelera** |

```text
╭─ ◆ bash-guard ─────────────────────────────────────────── ■■■□□ RIESGO MEDIO
│
│  fer@nas01 $ rm fichero.txt
│
│  ▲ QUÉ VA A HACER ESTE COMANDO
│      ➜ Eliminar permanentemente "fichero.txt"
│      • rm borra los ficheros de inmediato. NO usa papelera…
│
│  ◉ SIMULACIÓN — qué pasaría
│      • fichero.txt — fichero · 11 B · 1 línea · modificado hace 2 min · propietario fer
│         └ "fichero.txt" y su contenido quedarán inaccesibles
│
├──────────────────────────────────────────────────────────────────────────
│  ℹ ELIGE UNA OPCIÓN
│      [s] Sí — ejecutar el comando tal y como se ha escrito
│      [N] No — cancelarlo por completo; no se ejecuta nada (por defecto, pulsa ENTER)
│      [p] Papelera — en vez de borrar, MOVER los elementos a la papelera de bash-guard…
╰─▶ ¿Continuar? [s/N/p]:
```

## 📚 Índice

### Para usuarios y administradores
1. [Instalación](ES-Instalacion.md) — `apt install`, `.deb`, requisitos, verificación, desinstalación
2. [Uso](ES-Uso.md) — el flujo de confirmación, `explain`, cómo saltarse la comprobación, `sudo`
3. [Papelera de reciclaje](ES-Papelera.md) — mover, listar, restaurar, purga automática
4. [Configuración](ES-Configuracion.md) — el fichero maestro `/etc/bash-guard/config.toml` clave a clave
5. [Categorías y reglas](ES-Categorias-y-reglas.md) — qué comandos se vigilan y cómo se analizan
6. [Referencia de comandos](ES-Referencia-CLI.md) — todos los subcomandos de `bash-guard`
7. [Idioma](ES-Idioma.md) — inglés / español
8. [Auditoría](ES-Auditoria.md) — registro de decisiones en syslog / journald

### Para desarrolladores y mantenedores
9. [Arquitectura](ES-Arquitectura.md) — cómo funciona por dentro
10. [Compilación paso a paso](ES-Compilacion.md) — de cero a un binario y unos tests en verde
11. [Empaquetado .deb](ES-Empaquetado.md) — `scripts/build-deb.sh`, scripts de mantenedor
12. [Versiones y repositorio APT](ES-Publicacion.md) — política de versiones, firmas, rotación de claves
13. [Contribuir](ES-Contribuir.md) — añadir un analizador, traducciones, tests

### Ayuda
14. [Preguntas frecuentes y solución de problemas](ES-FAQ.md)
15. [Seguridad y limitaciones](ES-Seguridad.md)

## ⚡ En 30 segundos

```bash
sudo apt install bash-guard          # ver «Instalación» para añadir el repositorio
# abre un terminal NUEVO
bash-guard status                    # ¿está protegida esta shell?
bash-guard explain "rm -rf /var/www" # prueba sin ejecutar nada
bash-guard --help                    # ayuda completa
```

> **Filosofía:** bash-guard protege contra **errores humanos** en shells interactivas. No interfiere
> con scripts, cron ni automatizaciones, y no es una barrera de seguridad contra usuarios
> malintencionados (ver [Seguridad y limitaciones](ES-Seguridad.md)).
