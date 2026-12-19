//! Generic helpers: formatting, paths, users, external commands, filesystem
//! statistics, mounts, processes and SSH session information.

use std::ffi::{CStr, CString};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::i18n::is_es;
use crate::{tr, trf};

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let s = format!("{:.1} {}", v, UNITS[i]);
    if is_es() {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Thousands separators: 1,204 (en) / 1.204 (es).
pub fn fmt_count(n: u64) -> String {
    let s = n.to_string();
    let sep = if is_es() { '.' } else { ',' };
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Local time "YYYY-MM-DD HH:MM".
pub fn fmt_time(epoch: i64) -> String {
    // SAFETY: localtime_r writes into the provided tm struct only.
    unsafe {
        let t: libc::time_t = epoch as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return epoch.to_string();
        }
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        )
    }
}

/// Compact timestamp for file names: YYYYmmdd-HHMMSS.
pub fn stamp_for_name(epoch: i64) -> String {
    // SAFETY: see fmt_time.
    unsafe {
        let t: libc::time_t = epoch as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return epoch.to_string();
        }
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

/// Human duration: "3 days", "5 h", "12 min".
pub fn fmt_duration(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        trf!("{} s", "{} s", s)
    } else if s < 3600 {
        trf!("{} min", "{} min", s / 60)
    } else if s < 86400 {
        trf!("{} h", "{} h", s / 3600)
    } else {
        let d = s / 86400;
        if d == 1 {
            tr!("1 day", "1 día").to_string()
        } else {
            trf!("{} days", "{} días", d)
        }
    }
}

pub fn fmt_ago(epoch: i64) -> String {
    let d = fmt_duration(now_secs() - epoch);
    trf!("{} ago", "hace {}", d)
}

/// Quotes a word for display/copy-paste in a shell.
pub fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    let safe = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%^".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub fn mode_string(mode: u32) -> String {
    let kind = match mode & libc::S_IFMT {
        libc::S_IFDIR => 'd',
        libc::S_IFLNK => 'l',
        libc::S_IFCHR => 'c',
        libc::S_IFBLK => 'b',
        libc::S_IFIFO => 'p',
        libc::S_IFSOCK => 's',
        _ => '-',
    };
    let mut s = String::new();
    s.push(kind);
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (i, (bit, ch)) in bits.iter().enumerate() {
        let set = mode & bit != 0;
        let c = match i {
            2 if mode & 0o4000 != 0 => if set { 's' } else { 'S' },
            5 if mode & 0o2000 != 0 => if set { 's' } else { 'S' },
            8 if mode & 0o1000 != 0 => if set { 't' } else { 'T' },
            _ => if set { *ch } else { '-' },
        };
        s.push(c);
    }
    s
}

/// Localized description of a file type.
pub fn kind_name(meta: &std::fs::Metadata) -> String {
    let ft = meta.file_type();
    use std::os::unix::fs::FileTypeExt;
    if ft.is_symlink() {
        tr!("symbolic link", "enlace simbólico").into()
    } else if ft.is_dir() {
        tr!("directory", "directorio").into()
    } else if ft.is_block_device() {
        tr!("block device", "dispositivo de bloques").into()
    } else if ft.is_char_device() {
        tr!("character device", "dispositivo de caracteres").into()
    } else if ft.is_fifo() {
        tr!("named pipe", "tubería con nombre").into()
    } else if ft.is_socket() {
        "socket".into()
    } else {
        tr!("file", "fichero").into()
    }
}

// ---------------------------------------------------------------------------
// Globs and paths
// ---------------------------------------------------------------------------

pub fn has_glob_chars(s: &str) -> bool {
    s.contains('*') || s.contains('?') || s.contains('[')
}

/// fnmatch(3) wrapper. `pathname` makes `*` not match `/`.
pub fn glob_match(pattern: &str, s: &str, pathname: bool) -> bool {
    let (Ok(p), Ok(v)) = (CString::new(pattern), CString::new(s)) else {
        return false;
    };
    let flags = if pathname { libc::FNM_PATHNAME } else { 0 };
    // SAFETY: both pointers are valid NUL-terminated strings.
    unsafe { libc::fnmatch(p.as_ptr(), v.as_ptr(), flags) == 0 }
}

/// glob(3) expansion. Returns an empty vector when nothing matches.
pub fn expand_glob(pattern: &str) -> Vec<String> {
    let Ok(p) = CString::new(pattern) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // SAFETY: glob fills `g`, which is released with globfree.
    unsafe {
        let mut g: libc::glob_t = std::mem::zeroed();
        if libc::glob(p.as_ptr(), 0, None, &mut g) == 0 {
            for i in 0..g.gl_pathc {
                let ptr = *g.gl_pathv.add(i);
                if !ptr.is_null() {
                    out.push(CStr::from_ptr(ptr).to_string_lossy().into_owned());
                }
            }
        }
        libc::globfree(&mut g);
    }
    out
}

/// Lexical normalisation (no symlink resolution).
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::RootDir => out.push("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                if out.as_os_str() != "/" {
                    out.pop();
                }
            }
            Component::Normal(x) => out.push(x),
            Component::Prefix(_) => {}
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

pub fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

/// Absolute, lexically normalised path.
pub fn abs_path(s: &str) -> PathBuf {
    let p = Path::new(s);
    if p.is_absolute() {
        normalize(p)
    } else {
        normalize(&cwd().join(p))
    }
}

/// Absolute path with the parent directory resolved through symlinks
/// (the last component is kept, so symlinks themselves are not followed).
pub fn real_parent_path(s: &str) -> PathBuf {
    let abs = abs_path(s);
    match (abs.parent(), abs.file_name()) {
        (Some(parent), Some(name)) => match std::fs::canonicalize(parent) {
            Ok(rp) => rp.join(name),
            Err(_) => abs,
        },
        _ => abs,
    }
}

pub fn is_under(path: &Path, dir: &Path) -> bool {
    path == dir || path.starts_with(dir)
}

pub fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if let Some(home) = std::env::var_os("HOME") {
        let home = home.to_string_lossy().to_string();
        if home.len() > 1 {
            if s == home {
                return "~".into();
            }
            if let Some(rest) = s.strip_prefix(&(home.clone() + "/")) {
                return format!("~/{}", rest);
            }
        }
    }
    s
}

pub fn access_ok(path: &Path, mode: i32) -> bool {
    let Ok(c) = CString::new(path.as_os_str().to_string_lossy().as_bytes()) else {
        return false;
    };
    // SAFETY: valid C string.
    unsafe { libc::access(c.as_ptr(), mode) == 0 }
}

pub fn which(prog: &str) -> Option<PathBuf> {
    if prog.contains('/') {
        let p = PathBuf::from(prog);
        return if p.exists() { Some(p) } else { None };
    }
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    for dir in path.split(':').chain(["/usr/sbin", "/sbin"]) {
        if dir.is_empty() {
            continue;
        }
        let cand = Path::new(dir).join(prog);
        if let Ok(m) = std::fs::metadata(&cand) {
            if m.is_file() && m.mode() & 0o111 != 0 {
                return Some(cand);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Users and groups
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct UserInfo {
    pub name: String,
    pub uid: u32,
    pub home: String,
    pub shell: String,
}

/// Copies a possibly-NULL C string into an owned `String`.
///
/// # Safety
/// `p` must be NULL or point to a valid NUL-terminated string.
unsafe fn cstr_owned(p: *const libc::c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

/// Builds a `UserInfo` from a `passwd` filled by `getpw*_r`.
///
/// # Safety
/// The string fields of `pw` must be NULL or point to valid NUL-terminated
/// strings (they live in the caller's buffer, which must still be alive).
unsafe fn passwd_to_info(pw: &libc::passwd) -> Option<UserInfo> {
    Some(UserInfo {
        name: cstr_owned(pw.pw_name)?,
        uid: pw.pw_uid,
        home: cstr_owned(pw.pw_dir).unwrap_or_default(),
        shell: cstr_owned(pw.pw_shell).unwrap_or_default(),
    })
}

pub fn user_by_uid(uid: u32) -> Option<UserInfo> {
    // SAFETY: getpwuid_r only writes into `pwd` and `buf`, both alive for the
    // whole block. On success `res` == &pwd; we read `pwd` directly instead of
    // dereferencing `res`.
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut res);
        if rc != 0 || res.is_null() || !std::ptr::eq(res, &pwd) {
            return None;
        }
        passwd_to_info(&pwd)
    }
}

pub fn user_by_name(name: &str) -> Option<UserInfo> {
    let c = CString::new(name).ok()?;
    // SAFETY: see user_by_uid.
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwnam_r(c.as_ptr(), &mut pwd, buf.as_mut_ptr(), buf.len(), &mut res);
        if rc != 0 || res.is_null() || !std::ptr::eq(res, &pwd) {
            return None;
        }
        passwd_to_info(&pwd)
    }
}

pub fn user_name(uid: u32) -> String {
    user_by_uid(uid).map(|u| u.name).unwrap_or_else(|| uid.to_string())
}

pub fn group_name(gid: u32) -> String {
    // SAFETY: getgrgid_r only writes into `grp` and `buf`, both alive for the
    // whole block. On success `res` == &grp; we read `grp` directly instead of
    // dereferencing `res`, and `gr_name` (inside `buf`) is NULL-checked.
    unsafe {
        let mut grp: libc::group = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::group = std::ptr::null_mut();
        let rc = libc::getgrgid_r(gid, &mut grp, buf.as_mut_ptr(), buf.len(), &mut res);
        if rc != 0 || res.is_null() || !std::ptr::eq(res, &grp) {
            return gid.to_string();
        }
        cstr_owned(grp.gr_name).unwrap_or_else(|| gid.to_string())
    }
}

pub fn group_exists(name: &str) -> bool {
    if name.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let Ok(c) = CString::new(name) else { return false };
    // SAFETY: getgrnam_r writes into our buffers.
    unsafe {
        let mut grp: libc::group = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::group = std::ptr::null_mut();
        let rc = libc::getgrnam_r(c.as_ptr(), &mut grp, buf.as_mut_ptr(), buf.len(), &mut res);
        rc == 0 && !res.is_null()
    }
}

/// Supplementary groups of a user, read from /etc/group (local accounts).
pub fn groups_of(user: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string("/etc/group") {
        for line in text.lines() {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() >= 4 && f[3].split(',').any(|m| m == user) {
                out.push(f[0].to_string());
            }
        }
    }
    out
}

pub fn euid() -> u32 {
    // SAFETY: trivial libc call.
    unsafe { libc::geteuid() }
}

pub fn is_root() -> bool {
    euid() == 0
}

pub fn current_user() -> String {
    user_name(euid())
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "localhost".into())
}

// ---------------------------------------------------------------------------
// External commands (read-only probes)
// ---------------------------------------------------------------------------

pub struct CmdOut {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a read-only probe with a timeout. Returns `None` if the program is
/// missing, fails to start or exceeds the timeout (the whole process group
/// is then killed).
pub fn run_cmd(prog: &str, args: &[&str], timeout_ms: u64) -> Option<CmdOut> {
    let path = which(prog)?;
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .process_group(0)
        .spawn()
        .ok()?;
    let mut so = child.stdout.take()?;
    let mut se = child.stderr.take()?;
    let t1 = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = so.read_to_end(&mut v);
        v
    });
    let t2 = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = se.read_to_end(&mut v);
        v
    });
    let start = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code().unwrap_or(-1),
            Ok(None) => {
                if start.elapsed() > Duration::from_millis(timeout_ms) {
                    // SAFETY: killing the process group we created.
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => return None,
        }
    };
    let out = t1.join().unwrap_or_default();
    let err = t2.join().unwrap_or_default();
    Some(CmdOut {
        code,
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
    })
}

/// Convenience: stdout of a successful probe, trimmed.
pub fn probe(prog: &str, args: &[&str]) -> Option<String> {
    let o = run_cmd(prog, args, 3000)?;
    if o.code == 0 {
        Some(o.stdout.trim().to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Filesystem statistics
// ---------------------------------------------------------------------------

#[derive(Default, Debug)]
pub struct DirStats {
    pub files: u64,
    pub dirs: u64,
    pub links: u64,
    pub other: u64,
    pub bytes: u64,
    pub truncated: bool,
    pub unreadable: u64,
    pub mounts: Vec<PathBuf>,
    pub git_repos: Vec<PathBuf>,
    pub largest: Vec<(PathBuf, u64)>,
}

impl DirStats {
    pub fn entries(&self) -> u64 {
        self.files + self.dirs + self.links + self.other
    }
}

/// Walks a directory tree (without following symlinks) collecting statistics.
/// Bounded by `max_entries` and `max_ms`; `truncated` is set when stopped early.
pub fn walk_stats(root: &Path, max_entries: u64, max_ms: u64) -> DirStats {
    let mut st = DirStats::default();
    let start = Instant::now();
    let root_dev = std::fs::symlink_metadata(root).map(|m| m.dev()).ok();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if st.entries() >= max_entries || start.elapsed().as_millis() as u64 > max_ms {
            st.truncated = true;
            break;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => {
                st.unreadable += 1;
                continue;
            }
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                st.unreadable += 1;
                continue;
            };
            let ft = m.file_type();
            if ft.is_symlink() {
                st.links += 1;
            } else if ft.is_dir() {
                st.dirs += 1;
                if e.file_name() == ".git" && st.git_repos.len() < 5 {
                    st.git_repos.push(dir.clone());
                }
                if let Some(rd) = root_dev {
                    if m.dev() != rd {
                        // Another filesystem (disk, NAS share, /proc...): record it,
                        // do not descend (sizes of virtual filesystems are meaningless).
                        if st.mounts.len() < 10 {
                            st.mounts.push(p.clone());
                        }
                        continue;
                    }
                }
                stack.push(p);
            } else if ft.is_file() {
                st.files += 1;
                let size = m.len();
                st.bytes += size;
                insert_largest(&mut st.largest, p, size);
            } else {
                st.other += 1;
            }
        }
    }
    st
}

fn insert_largest(v: &mut Vec<(PathBuf, u64)>, p: PathBuf, size: u64) {
    const N: usize = 3;
    if v.len() < N || size > v.last().map(|x| x.1).unwrap_or(0) {
        v.push((p, size));
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(N);
    }
}

/// Counts lines of a small text file. `None` for binary or big files.
pub fn text_lines(path: &Path, max_bytes: u64) -> Option<usize> {
    let m = std::fs::metadata(path).ok()?;
    if m.len() > max_bytes {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if data.iter().take(8192).any(|b| *b == 0) {
        return None;
    }
    let n = data.iter().filter(|b| **b == b'\n').count();
    Some(if data.last().map(|b| *b != b'\n').unwrap_or(false) { n + 1 } else { n })
}

// ---------------------------------------------------------------------------
// Mounts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Mount {
    pub source: String,
    pub target: String,
    pub fstype: String,
}

fn unescape_mount(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() {
            let oct = &b[i + 1..i + 4];
            if oct.iter().all(|c| (b'0'..=b'7').contains(c)) {
                let v = (oct[0] - b'0') as u32 * 64 + (oct[1] - b'0') as u32 * 8 + (oct[2] - b'0') as u32;
                if v <= 255 {
                    out.push(v as u8);
                    i += 4;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn mounts() -> Vec<Mount> {
    let text = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 4 {
                return None;
            }
            Some(Mount {
                source: unescape_mount(f[0]),
                target: unescape_mount(f[1]),
                fstype: f[2].to_string(),
            })
        })
        .collect()
}

/// Mounts whose source is the given device (resolving /dev/disk/by-* links).
pub fn mounts_of_device(dev: &Path) -> Vec<Mount> {
    let real = std::fs::canonicalize(dev).unwrap_or_else(|_| dev.to_path_buf());
    let real_s = real.to_string_lossy().to_string();
    mounts()
        .into_iter()
        .filter(|m| {
            if !m.source.starts_with('/') {
                return false;
            }
            let ms = std::fs::canonicalize(&m.source)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| m.source.clone());
            ms == real_s || (ms.starts_with(&real_s) && is_partition_of(&ms, &real_s))
        })
        .collect()
}

/// True when `part` (e.g. /dev/sda1, /dev/nvme0n1p2) is a partition of `disk`.
fn is_partition_of(part: &str, disk: &str) -> bool {
    match part.strip_prefix(disk) {
        Some(rest) => {
            let rest = rest.strip_prefix('p').unwrap_or(rest);
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

pub fn mount_at(path: &Path) -> Option<Mount> {
    let p = path.to_string_lossy();
    mounts().into_iter().rev().find(|m| m.target == p)
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub comm: String,
    pub cmdline: String,
}

pub fn read_proc(pid: i32) -> Option<Proc> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let comm = stat[open + 1..close].to_string();
    let rest: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    let ppid = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let uid = std::fs::metadata(format!("/proc/{}", pid)).map(|m| m.uid()).unwrap_or(0);
    let cmdline = std::fs::read(format!("/proc/{}/cmdline", pid))
        .map(|v| {
            String::from_utf8_lossy(&v)
                .split('\0')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    Some(Proc { pid, ppid, uid, comm, cmdline })
}

pub fn processes() -> Vec<Proc> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            if let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) {
                if let Some(p) = read_proc(pid) {
                    out.push(p);
                }
            }
        }
    }
    out.sort_by_key(|p| p.pid);
    out
}

pub fn uptime_secs() -> Option<i64> {
    let t = std::fs::read_to_string("/proc/uptime").ok()?;
    t.split_whitespace().next()?.parse::<f64>().ok().map(|v| v as i64)
}

// ---------------------------------------------------------------------------
// SSH session
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SshInfo {
    pub client_ip: String,
    pub server_ip: String,
    pub server_port: u16,
}

/// Information about the SSH connection this shell runs in (if any).
pub fn ssh_session() -> Option<SshInfo> {
    if let Ok(v) = std::env::var("SSH_CONNECTION") {
        let f: Vec<&str> = v.split_whitespace().collect();
        if f.len() == 4 {
            return Some(SshInfo {
                client_ip: f[0].to_string(),
                server_ip: f[2].to_string(),
                server_port: f[3].parse().unwrap_or(22),
            });
        }
    }
    if let Ok(v) = std::env::var("SSH_CLIENT") {
        let f: Vec<&str> = v.split_whitespace().collect();
        if f.len() == 3 {
            return Some(SshInfo {
                client_ip: f[0].to_string(),
                server_ip: String::new(),
                server_port: f[2].parse().unwrap_or(22),
            });
        }
    }
    None
}

/// Network interface used to reach the SSH client (via `ip route get`).
pub fn ssh_interface(ssh: &SshInfo) -> Option<String> {
    let out = probe("ip", &["-o", "route", "get", &ssh.client_ip])?;
    let words: Vec<&str> = out.split_whitespace().collect();
    words.iter().position(|w| *w == "dev").and_then(|i| words.get(i + 1)).map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KiB");
    }

    #[test]
    fn counts() {
        assert_eq!(fmt_count(1234567), "1,234,567");
        assert_eq!(fmt_count(12), "12");
    }

    #[test]
    fn norm() {
        assert_eq!(normalize(Path::new("/a/b/../c/./d")), PathBuf::from("/a/c/d"));
        assert_eq!(normalize(Path::new("/../..")), PathBuf::from("/"));
    }

    #[test]
    fn modes() {
        assert_eq!(mode_string(0o100644), "-rw-r--r--");
        assert_eq!(mode_string(0o104755), "-rwsr-xr-x");
        assert_eq!(mode_string(0o41777), "drwxrwxrwt");
    }

    #[test]
    fn quoting() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("file.txt"), "file.txt");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn partitions() {
        assert!(is_partition_of("/dev/sda1", "/dev/sda"));
        assert!(is_partition_of("/dev/nvme0n1p2", "/dev/nvme0n1"));
        assert!(!is_partition_of("/dev/sdab", "/dev/sda"));
    }

    #[test]
    fn mount_unescape() {
        assert_eq!(unescape_mount("/mnt/my\\040disk"), "/mnt/my disk");
    }
}
