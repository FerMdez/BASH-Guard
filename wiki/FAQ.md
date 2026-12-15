# FAQ & troubleshooting

> 🌐 **Language:** English · [Español](ES-FAQ.md)

### I installed bash-guard but `rm` does not ask

1. Did you open a **new terminal**? Shells opened before the installation do not have the hook.
2. `bash-guard status` → "This shell".
3. `type rm` must say `rm is a function`.
4. Is it an interactive **Bash** shell? (zsh, fish, sh are not supported).
5. Is `BASH_GUARD=off` or `BASH_GUARD_NO_HOOK` set in your environment?
6. `general.enabled = false` or the category disabled? `bash-guard rules`.
7. Does the file exist? If not, `rm` would delete nothing and no question is asked.
8. Does your `~/.bashrc` run `unset -f rm` or redefine `rm`? A user function defined **later**
   replaces bash-guard's.

### Does it affect my scripts, cron or Ansible?

No. The hook is only loaded if the shell is **interactive** (`$-` contains `i`). `bash script.sh`,
cron, `ssh host 'command'` and automation tools run commands directly.

### And if I run a script with `source script.sh` in my shell?

Then it **does** run inside your interactive shell and critical commands will ask. Use
`bash script.sh` or, inside the script, `command rm …`.

### How much does it slow things down?

Unguarded commands: not at all (bash-guard does not run). Guarded ones: a few milliseconds to check
whether they are critical. Expensive simulations (huge directories, `apt-get -s`) are time-bounded.

### I only want it to ask about really serious things

```bash
sudo bash-guard config set general.min_risk high
```

### I want to stop guarding `find` (or anything else)

```bash
sudo bash-guard rules remove find
```

### `sudo` asks for the password after my confirmation

That is expected: bash-guard asks **before** `sudo` runs, so you can cancel without having typed the
password.

### I chose "trash" with `sudo rm` and I don't see it in `bash-guard trash list`

It was moved as root, to root's recycle bin: `sudo bash-guard trash list`.

### The warning shows strange characters

Your terminal or font does not support Unicode: `sudo bash-guard config set general.unicode false`.
No colours: `general.color never` or `export NO_COLOR=1`.

### Error "the configuration file has errors"

```bash
bash-guard config validate          # shows line and reason
sudo bash-guard config edit         # fix it with validation
sudo bash-guard config reset        # or go back to the defaults
```

Meanwhile bash-guard **keeps protecting** with the default values.

### The recycle bin takes a lot of space

```bash
bash-guard status
sudo bash-guard trash list --all
sudo bash-guard config set trash.retention_days 7
sudo bash-guard trash purge
```

### How do I disable it temporarily for the whole system?

```bash
sudo bash-guard disable     # …maintenance…
sudo bash-guard enable
```

### It warned me that I may lose SSH access, what should I do?

- Make sure you have alternative access (provider console, IPMI/iLO, KVM).
- Schedule a rollback: `sudo shutdown -r +5` before the change; if all goes well,
  `sudo shutdown -c`. For networking, use `sudo netplan try`.
- For UFW: `sudo ufw allow OpenSSH` before `ufw enable`.

### `apt update` fails with `EXPKEYSIG` / `NO_PUBKEY`

See [Releases & APT repository → Checks](Releases.md#checks).

### Does it work in containers, WSL, Proxmox, OpenMediaVault, TrueNAS SCALE, Raspberry Pi?

Yes, on any Debian/Ubuntu system with Bash. Without systemd, the purge uses cron. On WSL the
network/SSH warnings may be less relevant.

### Build error "the compiler unexpectedly panicked"

See [Building → known issues](Building.md#known-issues).
