# Language

> 🌐 **Language:** English · [Español](ES-Idioma.md)

bash-guard is fully translated into **English** (default) and **Spanish**: cards, help, error
messages, tables, status, recycle bin…

## Detection at installation

At installation (only if `/etc/bash-guard/config.toml` does not exist) it looks, in this order, at:

1. `LC_ALL`, `LC_MESSAGES`, `LANG` of the installation environment;
2. `LANGUAGE` (`:`-separated list);
3. `/etc/default/locale` and `/etc/locale.conf`.

If the first value with information starts with `es` (`es_ES.UTF-8`, `es_MX`, `es_AR`…),
`language = "es"` is written; otherwise `"en"`. `C` and `POSIX` do not count.

## Changing it at any time

```bash
sudo bash-guard lang es      # español
sudo bash-guard lang en      # English
bash-guard lang              # show the current one
```

or in the master file:

```toml
[general]
language = "en"
```

The language is **global** to the whole system (the tool is designed for servers managed by a
team).

## Keys

| | English | Español |
|---|---|---|
| Yes | `y` | `s` |
| No (default) | `N` / ENTER | `N` / ENTER |
| Trash | `t` | `p` |

The keys of both languages are always accepted.

## Translating into another language

See [Contributing](Contributing.md#translations).
