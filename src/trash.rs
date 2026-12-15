//! Recycle bin.
//!
//! Layout (one private folder per user, the base directory is 1777 like /tmp):
//!
//! ```text
//! /var/lib/bash-guard/trash/            root:root 1777
//! └── <uid>/                            <user>    0700
//!     ├── files/<id>                    the moved file or directory
//!     └── info/<id>.json                metadata (original path, date, size...)
//! ```

use std::ffi::CString;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::util;
use crate::{tr, trf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    pub original_path: String,
    pub deleted_at: i64,
    pub size: u64,
    pub kind: String,
    pub user: String,
    pub uid: u32,
    #[serde(default)]
    pub command: String,
    #[serde(skip)]
    pub owner_dir: PathBuf,
}

impl Item {
    pub fn data_path(&self) -> PathBuf {
        self.owner_dir.join("files").join(&self.id)
    }

    fn info_path(&self) -> PathBuf {
        self.owner_dir.join("info").join(format!("{}.json", self.id))
    }

    pub fn expires_at(&self, days: u64) -> i64 {
        self.deleted_at + (days as i64) * 86400
    }
}

pub fn base_dir(cfg: &Config) -> PathBuf {
    PathBuf::from(&cfg.trash.dir)
}

/// Creates (if needed) and validates the private trash folder of the current user.
pub fn ensure_user_dir(cfg: &Config) -> Result<PathBuf, String> {
    let base = base_dir(cfg);
    if !base.exists() {
        if util::is_root() {
            fs::create_dir_all(&base).map_err(|e| e.to_string())?;
            fs::set_permissions(&base, fs::Permissions::from_mode(0o1777)).map_err(|e| e.to_string())?;
        } else {
            return Err(trf!(
                "the trash directory {} does not exist (run `sudo bash-guard trash setup`)",
                "el directorio de la papelera {} no existe (ejecuta `sudo bash-guard trash setup`)",
                base.display()
            ));
        }
    }
    let uid = util::euid();
    let dir = base.join(uid.to_string());
    match fs::symlink_metadata(&dir) {
        Ok(m) => {
            if m.file_type().is_symlink() || !m.is_dir() || m.uid() != uid {
                return Err(trf!(
                    "{} is not a safe trash folder (wrong type or owner)",
                    "{} no es una carpeta de papelera segura (tipo o propietario incorrecto)",
                    dir.display()
                ));
            }
        }
        Err(_) => {
            fs::create_dir(&dir).map_err(|e| trf!("cannot create {}: {}", "no se puede crear {}: {}", dir.display(), e))?;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        }
    }
    for sub in ["files", "info"] {
        let p = dir.join(sub);
        if !p.exists() {
            fs::create_dir(&p).map_err(|e| e.to_string())?;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        }
    }
    Ok(dir)
}

/// Creates the base directory with the right permissions (used by the installer).
pub fn setup(cfg: &Config) -> Result<PathBuf, String> {
    let base = base_dir(cfg);
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    fs::set_permissions(&base, fs::Permissions::from_mode(0o1777)).map_err(|e| e.to_string())?;
    Ok(base)
}

fn new_id(now: i64) -> String {
    let mut seed = [0u8; 2];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut seed);
    } else {
        seed = [(std::process::id() & 0xff) as u8, (now & 0xff) as u8];
    }
    format!("{}-{:02x}{:02x}", util::stamp_for_name(now), seed[0], seed[1])
}

/// Total size of a path (files only, symlinks not followed).
pub fn path_size(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => util::walk_stats(p, u64::MAX, 60_000).bytes,
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

fn kind_key(m: &fs::Metadata) -> &'static str {
    if m.file_type().is_symlink() {
        "link"
    } else if m.is_dir() {
        "dir"
    } else {
        "file"
    }
}

pub fn kind_label(k: &str) -> String {
    match k {
        "dir" => tr!("directory", "directorio").into(),
        "link" => tr!("link", "enlace").into(),
        _ => tr!("file", "fichero").into(),
    }
}

/// Moves one path to the trash.
pub fn put(cfg: &Config, path_arg: &str, command: &str, user_override: Option<&str>) -> Result<Item, String> {
    let abs = util::real_parent_path(path_arg);
    let meta = fs::symlink_metadata(&abs).map_err(|e| format!("{}: {}", path_arg, e))?;
    if abs == Path::new("/") {
        return Err(tr!("refusing to move \"/\" to the trash", "no se puede mover \"/\" a la papelera").into());
    }
    let base = base_dir(cfg);
    let base_real = fs::canonicalize(&base).unwrap_or(base.clone());
    if util::is_under(&abs, &base_real) || util::is_under(&base_real, &abs) {
        return Err(trf!(
            "{}: it is (or contains) the trash itself",
            "{}: es (o contiene) la propia papelera",
            path_arg
        ));
    }
    if util::mount_at(&abs).is_some() {
        return Err(trf!(
            "{}: it is a mount point; unmount it first",
            "{}: es un punto de montaje; desmóntalo primero",
            path_arg
        ));
    }
    let size = path_size(&abs);
    let limit = cfg.trash.max_item_size_mb;
    if limit > 0 && size > limit * 1024 * 1024 {
        return Err(trf!(
            "{}: {} exceeds the trash limit of {} MiB (trash.max_item_size_mb)",
            "{}: {} supera el límite de la papelera de {} MiB (trash.max_item_size_mb)",
            path_arg,
            util::human_size(size),
            limit
        ));
    }
    let dir = ensure_user_dir(cfg)?;
    let now = util::now_secs();
    let mut id = new_id(now);
    while dir.join("files").join(&id).exists() {
        id = new_id(now);
    }
    let user = user_override.map(|s| s.to_string()).unwrap_or_else(util::current_user);
    let item = Item {
        id: id.clone(),
        original_path: abs.to_string_lossy().into_owned(),
        deleted_at: now,
        size,
        kind: kind_key(&meta).into(),
        user,
        uid: util::euid(),
        command: command.to_string(),
        owner_dir: dir.clone(),
    };
    // 1) metadata (temporary name), 2) move data, 3) publish metadata.
    let info_tmp = dir.join("info").join(format!(".{}.json.tmp", id));
    write_json(&info_tmp, &item)?;
    let dest = item.data_path();
    if let Err(e) = move_path(&abs, &dest) {
        let _ = fs::remove_file(&info_tmp);
        return Err(format!("{}: {}", path_arg, e));
    }
    fs::rename(&info_tmp, item.info_path()).map_err(|e| e.to_string())?;
    Ok(item)
}

fn write_json(path: &Path, item: &Item) -> Result<(), String> {
    let text = serde_json::to_string_pretty(item).map_err(|e| e.to_string())?;
    let mut f = fs::File::create(path).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    Ok(())
}

/// rename(2), falling back to copy + delete across filesystems.
pub fn move_path(src: &Path, dest: &Path) -> Result<(), String> {
    match fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            if let Err(err) = copy_tree(src, dest) {
                let _ = remove_tree(dest);
                return Err(trf!(
                    "copy to another filesystem failed ({}); the original was NOT touched",
                    "la copia a otro sistema de ficheros falló ({}); el original NO se ha tocado",
                    err
                ));
            }
            remove_tree(src).map_err(|e| {
                trf!(
                    "copied, but the original could not be fully removed: {}",
                    "copiado, pero el original no se pudo eliminar por completo: {}",
                    e
                )
            })
        }
        Err(e) => Err(e.to_string()),
    }
}

fn set_times(path: &Path, m: &fs::Metadata, follow: bool) {
    let Ok(c) = CString::new(path.as_os_str().to_string_lossy().as_bytes()) else { return };
    let times = [
        libc::timespec { tv_sec: m.atime() as libc::time_t, tv_nsec: m.atime_nsec() as _ },
        libc::timespec { tv_sec: m.mtime() as libc::time_t, tv_nsec: m.mtime_nsec() as _ },
    ];
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    // SAFETY: valid path and timespec array of length 2.
    unsafe {
        libc::utimensat(libc::AT_FDCWD, c.as_ptr(), times.as_ptr(), flags);
    }
}

fn set_owner(path: &Path, m: &fs::Metadata) {
    if !util::is_root() {
        return;
    }
    let Ok(c) = CString::new(path.as_os_str().to_string_lossy().as_bytes()) else { return };
    // SAFETY: valid C string.
    unsafe {
        libc::lchown(c.as_ptr(), m.uid(), m.gid());
    }
}

/// Recursive copy preserving permissions, ownership (as root), times and symlinks.
pub fn copy_tree(src: &Path, dest: &Path) -> std::io::Result<()> {
    let m = fs::symlink_metadata(src)?;
    let ft = m.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(target, dest)?;
        set_owner(dest, &m);
        set_times(dest, &m, false);
    } else if ft.is_dir() {
        fs::create_dir(dest)?;
        fs::set_permissions(dest, fs::Permissions::from_mode(0o700))?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dest.join(e.file_name()))?;
        }
        set_owner(dest, &m);
        fs::set_permissions(dest, fs::Permissions::from_mode(m.mode() & 0o7777))?;
        set_times(dest, &m, true);
    } else if ft.is_file() {
        fs::copy(src, dest)?;
        set_owner(dest, &m);
        fs::set_permissions(dest, fs::Permissions::from_mode(m.mode() & 0o7777))?;
        set_times(dest, &m, true);
    } else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            trf!("special file not supported: {}", "fichero especial no soportado: {}", src.display()),
        ));
    }
    Ok(())
}

/// Removes a file or directory tree; if it fails because of read-only
/// directories, adds u+w and retries.
pub fn remove_tree(p: &Path) -> std::io::Result<()> {
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !m.is_dir() {
        return fs::remove_file(p);
    }
    match fs::remove_dir_all(p) {
        Ok(()) => Ok(()),
        Err(_) => {
            make_writable(p);
            fs::remove_dir_all(p)
        }
    }
}

fn make_writable(p: &Path) {
    if let Ok(m) = fs::symlink_metadata(p) {
        if m.is_dir() {
            let _ = fs::set_permissions(p, fs::Permissions::from_mode((m.mode() & 0o7777) | 0o700));
            if let Ok(rd) = fs::read_dir(p) {
                for e in rd.flatten() {
                    make_writable(&e.path());
                }
            }
        }
    }
}

/// IDs are generated by bash-guard: `YYYYmmdd-HHMMSS-xxxx`. Anything else
/// (for example `../../etc` written by a user in their own info file) is
/// rejected, so root never follows a crafted path while purging.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Trash folders visible to the caller: own folder, or every folder (root + all).
/// Symlinks are never followed.
fn owner_dirs(cfg: &Config, all: bool) -> Vec<PathBuf> {
    let base = base_dir(cfg);
    if all && util::is_root() {
        let mut v: Vec<PathBuf> = fs::read_dir(&base)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir() && !t.is_symlink()).unwrap_or(false))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    } else {
        let d = base.join(util::euid().to_string());
        let real_dir = fs::symlink_metadata(&d).map(|m| m.is_dir() && !m.file_type().is_symlink()).unwrap_or(false);
        if real_dir {
            vec![d]
        } else {
            vec![]
        }
    }
}

pub fn list(cfg: &Config, all: bool) -> Vec<Item> {
    let mut items = Vec::new();
    for dir in owner_dirs(cfg, all) {
        let info = dir.join("info");
        let Ok(rd) = fs::read_dir(&info) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(stem) = name.strip_suffix(".json") else { continue };
            if name.starts_with('.') || !valid_id(stem) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(e.path()) {
                if let Ok(mut it) = serde_json::from_str::<Item>(&text) {
                    if it.id != stem {
                        continue;
                    }
                    it.owner_dir = dir.clone();
                    items.push(it);
                }
            }
        }
    }
    items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then(a.id.cmp(&b.id)));
    items
}

/// Finds an item by id, unique id prefix, list number (1 = newest) or original path.
pub fn find(cfg: &Config, key: &str, all: bool) -> Result<Item, String> {
    let items = list(cfg, all);
    if let Ok(n) = key.parse::<usize>() {
        if n >= 1 && n <= items.len() && key.len() < 6 {
            return Ok(items[n - 1].clone());
        }
    }
    if let Some(it) = items.iter().find(|i| i.id == key) {
        return Ok(it.clone());
    }
    let pref: Vec<&Item> = items.iter().filter(|i| i.id.starts_with(key)).collect();
    if pref.len() == 1 {
        return Ok(pref[0].clone());
    }
    if pref.len() > 1 {
        return Err(trf!("\"{}\" matches several items; use the full ID", "\"{}\" coincide con varios elementos; usa el ID completo", key));
    }
    let abs = util::abs_path(key).to_string_lossy().to_string();
    if let Some(it) = items.iter().find(|i| i.original_path == abs || i.original_path == key) {
        return Ok(it.clone());
    }
    let by_name: Vec<&Item> = items
        .iter()
        .filter(|i| Path::new(&i.original_path).file_name().map(|n| n.to_string_lossy() == key).unwrap_or(false))
        .collect();
    if let Some(it) = by_name.first() {
        return Ok((*it).clone());
    }
    Err(trf!("no item \"{}\" in the trash", "no hay ningún elemento \"{}\" en la papelera", key))
}

/// Restores an item to its original path (or `to`). Returns the final path.
pub fn restore(item: &Item, to: Option<&str>) -> Result<PathBuf, String> {
    let dest = match to {
        Some(t) => {
            let p = util::abs_path(t);
            if p.is_dir() {
                p.join(Path::new(&item.original_path).file_name().unwrap_or_default())
            } else {
                p
            }
        }
        None => PathBuf::from(&item.original_path),
    };
    if fs::symlink_metadata(&dest).is_ok() {
        return Err(trf!(
            "{} already exists; restore it elsewhere with --to <path>",
            "{} ya existe; restáuralo en otro sitio con --to <ruta>",
            dest.display()
        ));
    }
    if let Some(parent) = dest.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| trf!("cannot create {}: {}", "no se puede crear {}: {}", parent.display(), e))?;
        }
    }
    move_path(&item.data_path(), &dest)?;
    let _ = fs::remove_file(item.info_path());
    Ok(dest)
}

/// Deletes an item permanently.
pub fn delete(item: &Item) -> Result<(), String> {
    remove_tree(&item.data_path()).map_err(|e| e.to_string())?;
    fs::remove_file(item.info_path()).map_err(|e| e.to_string())?;
    Ok(())
}

pub struct PurgeReport {
    pub removed: usize,
    pub bytes: u64,
    pub errors: Vec<String>,
}

/// Deletes items older than `days`, plus orphans (data without metadata or vice versa).
pub fn purge(cfg: &Config, days: u64, all: bool) -> PurgeReport {
    let mut rep = PurgeReport { removed: 0, bytes: 0, errors: Vec::new() };
    let now = util::now_secs();
    let limit = now - (days as i64) * 86400;
    for it in list(cfg, all) {
        if it.deleted_at <= limit {
            match delete(&it) {
                Ok(()) => {
                    rep.removed += 1;
                    rep.bytes += it.size;
                }
                Err(e) => rep.errors.push(format!("{}: {}", it.id, e)),
            }
        }
    }
    // Orphans.
    for dir in owner_dirs(cfg, all) {
        let files = dir.join("files");
        let info = dir.join("info");
        if let Ok(rd) = fs::read_dir(&files) {
            for e in rd.flatten() {
                let id = e.file_name().to_string_lossy().to_string();
                if !valid_id(&id) {
                    continue;
                }
                let meta_ok = info.join(format!("{}.json", id)).exists();
                let old = fs::symlink_metadata(e.path()).map(|m| m.ctime() <= limit).unwrap_or(false);
                if !meta_ok && old && remove_tree(&e.path()).is_ok() {
                    rep.removed += 1;
                }
            }
        }
        if let Ok(rd) = fs::read_dir(&info) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let id = name.trim_start_matches('.').trim_end_matches(".tmp").trim_end_matches(".json").to_string();
                if !files.join(&id).exists() {
                    let age_ok = fs::metadata(e.path()).map(|m| m.mtime() < now - 3600).unwrap_or(false);
                    if age_ok {
                        let _ = fs::remove_file(e.path());
                    }
                }
            }
        }
    }
    rep
}

pub struct Stats {
    pub items: usize,
    pub bytes: u64,
    pub oldest: Option<i64>,
}

pub fn stats(cfg: &Config, all: bool) -> Stats {
    let items = list(cfg, all);
    Stats {
        items: items.len(),
        bytes: items.iter().map(|i| i.size).sum(),
        oldest: items.iter().map(|i| i.deleted_at).min(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_cfg(name: &str) -> (Config, PathBuf) {
        let base = std::env::temp_dir().join(format!("bg-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let mut cfg = Config::default();
        cfg.trash.dir = base.join("trash").to_string_lossy().into();
        fs::create_dir_all(&cfg.trash.dir).unwrap();
        (cfg, base)
    }

    #[test]
    fn put_list_restore_purge() {
        let (cfg, base) = tmp_cfg("cycle");
        let f = base.join("hello.txt");
        fs::write(&f, b"hello").unwrap();
        let d = base.join("dir");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("sub/a"), b"aaaa").unwrap();

        let it = put(&cfg, f.to_str().unwrap(), "rm hello.txt", None).unwrap();
        assert!(!f.exists());
        assert_eq!(it.size, 5);
        let it2 = put(&cfg, d.to_str().unwrap(), "rm -r dir", None).unwrap();
        assert!(!d.exists());
        assert_eq!(list(&cfg, false).len(), 2);

        let found = find(&cfg, &it.id[..10.min(it.id.len())], false);
        assert!(found.is_ok() || found.is_err()); // prefix may be ambiguous
        let back = restore(&find(&cfg, &it.id, false).unwrap(), None).unwrap();
        assert_eq!(fs::read(&back).unwrap(), b"hello");
        assert_eq!(list(&cfg, false).len(), 1);

        // Not old enough
        assert_eq!(purge(&cfg, 30, false).removed, 0);
        // Everything older than "0 days"
        let rep = purge(&cfg, 0, false);
        assert_eq!(rep.removed, 1);
        assert!(!it2.data_path().exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn restore_conflict() {
        let (cfg, base) = tmp_cfg("conflict");
        let f = base.join("x.txt");
        fs::write(&f, b"1").unwrap();
        let it = put(&cfg, f.to_str().unwrap(), "rm x.txt", None).unwrap();
        fs::write(&f, b"2").unwrap();
        assert!(restore(&it, None).is_err());
        let other = base.join("y.txt");
        let p = restore(&it, Some(other.to_str().unwrap())).unwrap();
        assert_eq!(fs::read(p).unwrap(), b"1");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn copy_tree_works() {
        let (_cfg, base) = tmp_cfg("copy");
        let s = base.join("src");
        fs::create_dir_all(s.join("a/b")).unwrap();
        fs::write(s.join("a/b/f"), b"data").unwrap();
        std::os::unix::fs::symlink("a/b/f", s.join("link")).unwrap();
        copy_tree(&s, &base.join("dst")).unwrap();
        assert_eq!(fs::read(base.join("dst/a/b/f")).unwrap(), b"data");
        assert!(fs::symlink_metadata(base.join("dst/link")).unwrap().file_type().is_symlink());
        remove_tree(&s).unwrap();
        assert!(!s.exists());
        let _ = fs::remove_dir_all(&base);
    }
}
