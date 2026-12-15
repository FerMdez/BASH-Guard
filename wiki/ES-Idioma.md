# Idioma

> 🌐 **Idioma:** Español · [English](Language.md)

bash-guard está completamente traducido al **inglés** (por defecto) y al **español**: tarjetas,
ayuda, mensajes de error, tablas, estado, papelera…

## Detección en la instalación

Al instalar (solo si `/etc/bash-guard/config.toml` no existe) se mira, por este orden:

1. `LC_ALL`, `LC_MESSAGES`, `LANG` del entorno de la instalación;
2. `LANGUAGE` (lista separada por `:`);
3. `/etc/default/locale` y `/etc/locale.conf`.

Si el primer valor con información empieza por `es` (`es_ES.UTF-8`, `es_MX`, `es_AR`…), se escribe
`language = "es"`; en otro caso `"en"`. `C` y `POSIX` no cuentan.

## Cambiarlo en cualquier momento

```bash
sudo bash-guard lang es      # español
sudo bash-guard lang en      # English
bash-guard lang              # ver el actual
```

o en el fichero maestro:

```toml
[general]
language = "es"
```

El idioma es **global** para todo el sistema (la herramienta está pensada para servidores
administrados por un equipo).

## Teclas

| | Español | English |
|---|---|---|
| Sí | `s` | `y` |
| No (defecto) | `N` / ENTER | `N` / ENTER |
| Papelera | `p` | `t` |

Las teclas de ambos idiomas se aceptan siempre.

## Traducir a otro idioma

Ver [Contribuir](ES-Contribuir.md#traducciones).
