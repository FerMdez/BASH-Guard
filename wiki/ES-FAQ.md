# Preguntas frecuentes y solución de problemas

> 🌐 **Idioma:** Español · [English](FAQ.md)

### He instalado bash-guard pero `rm` no pregunta

1. ¿Has abierto un **terminal nuevo**? Las shells abiertas antes de instalar no tienen el gancho.
2. `bash-guard status` → «Esta shell».
3. `type rm` debe decir `rm is a function`.
4. ¿Es una shell interactiva de **Bash**? (zsh, fish, sh no están soportadas).
5. ¿`BASH_GUARD=off` o `BASH_GUARD_NO_HOOK` en tu entorno?
6. ¿`general.enabled = false` o la categoría desactivada? `bash-guard rules`.
7. ¿El fichero existe? Si no existe, `rm` no borraría nada y no se pregunta.
8. ¿Tu `~/.bashrc` hace `unset -f rm` o redefine `rm`? Una función de usuario definida **después**
   sustituye a la de bash-guard.

### ¿Afecta a mis scripts, cron o Ansible?

No. El gancho solo se carga si la shell es **interactiva** (`$-` contiene `i`). `bash script.sh`,
cron, `ssh host 'comando'` y las herramientas de automatización ejecutan los comandos directamente.

### ¿Y si ejecuto un script con `source script.sh` en mi shell?

Entonces **sí** se ejecuta dentro de tu shell interactiva y los comandos críticos preguntarán. Usa
`bash script.sh` o, dentro del script, `command rm …`.

### ¿Cuánto ralentiza?

Los comandos no vigilados: nada (no se ejecuta bash-guard). Los vigilados: unos pocos milisegundos
para comprobar si son críticos. Las simulaciones costosas (directorios enormes, `apt-get -s`) están
limitadas en tiempo.

### Quiero que pregunte solo lo realmente grave

```bash
sudo bash-guard config set general.min_risk high
```

### Quiero dejar de vigilar `find` (o cualquier otro)

```bash
sudo bash-guard rules remove find
```

### `sudo` pide la contraseña después de mi confirmación

Es lo esperado: bash-guard pregunta **antes** de que `sudo` se ejecute, para que puedas cancelar sin
haber escrito la contraseña.

### Elegí «papelera» con `sudo rm` y no lo veo en `bash-guard trash list`

Se movió como root, a la papelera de root: `sudo bash-guard trash list`.

### El aviso se ve con caracteres raros

Tu terminal o fuente no soporta Unicode: `sudo bash-guard config set general.unicode false`.
Sin colores: `general.color never` o `export NO_COLOR=1`.

### Error «the configuration file has errors»

```bash
bash-guard config validate          # indica línea y motivo
sudo bash-guard config edit         # corrige con validación
sudo bash-guard config reset        # o vuelve a los valores por defecto
```

Mientras tanto bash-guard **sigue protegiendo** con los valores por defecto.

### La papelera ocupa mucho

```bash
bash-guard status
sudo bash-guard trash list --all
sudo bash-guard config set trash.retention_days 7
sudo bash-guard trash purge
```

### ¿Cómo lo desactivo temporalmente para todo el sistema?

```bash
sudo bash-guard disable     # …mantenimiento…
sudo bash-guard enable
```

### Me ha avisado de que puedo perder el acceso SSH, ¿qué hago?

- Asegúrate de tener acceso alternativo (consola del proveedor, IPMI/iLO, KVM).
- Programa una vuelta atrás: `sudo shutdown -r +5` antes del cambio; si todo va bien,
  `sudo shutdown -c`. Para red, usa `sudo netplan try`.
- Para UFW: `sudo ufw allow OpenSSH` antes de `ufw enable`.

### `apt update` falla con `EXPKEYSIG` / `NO_PUBKEY`

Ver [Versiones y repositorio APT → Comprobaciones](ES-Publicacion.md#comprobaciones).

### ¿Funciona en contenedores, WSL, Proxmox, OpenMediaVault, TrueNAS SCALE, Raspberry Pi?

Sí, en cualquier sistema Debian/Ubuntu con Bash. Sin systemd, la purga usa cron. En WSL los avisos
de red/SSH pueden ser menos relevantes.

### Error de compilación «the compiler unexpectedly panicked»

Ver [Compilación → problemas conocidos](ES-Compilacion.md#problemas-conocidos).
