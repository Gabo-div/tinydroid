//! Who takes addresses with a name of their own, for the desktops of Linux: a .desktop file of this user, there as long as an answer may come.
use std::io::{Read, Write};
use std::os::unix::net::*;
use std::sync::Mutex;

/// One .desktop file for each device folder, so two devices on one computer do not step on each other.
fn desktop(data: &str) -> String {
    let p = std::fs::canonicalize(data).map_or_else(|_| data.to_string(), |p| p.to_string_lossy().into_owned());
    let h = p.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3));
    format!("tinydroid-links-{h:016x}.desktop")
}
fn ours(name: &str) -> bool { name == "tinydroid-links.desktop" || name.starts_with("tinydroid-links-") && name.ends_with(".desktop") }
fn folder() -> Option<String> { std::env::var("XDG_DATA_HOME").ok().filter(|x| x.starts_with('/')).or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.local/share"))).map(|d| format!("{d}/applications")) }
fn ask(p: &str, a: &[&str]) -> Option<String> { let o = std::process::Command::new(p).args(a).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?; Some(String::from_utf8_lossy(&o.stdout).trim().to_string()) }
fn known() { if let Some(d) = folder() { ask("update-desktop-database", &[&d]); } }
/// Be the one for these names, all but those that somebody has already. Returns which.
pub fn claim(data: &str, names: &[String], start: &[String]) -> Vec<String> {
    let Some(d) = folder() else { return vec![] };
    let l: Vec<String> = names.iter().filter(|n| ask("xdg-mime", &["query", "default", &format!("x-scheme-handler/{n}")]).map_or(true, |x| x.is_empty() || ours(&x))).cloned().collect();
    if l.is_empty() { return l; }
    let mine = desktop(data);
    // if another Tinydroid already waits for one of these names, this one takes it over without touching the rest of its list
    for n in super::fs::names(&d).unwrap_or_default() {
        if n == mine || !ours(&n) { continue; }
        let p = format!("{d}/{n}");
        let Ok(t) = std::fs::read_to_string(&p) else { continue };
        let mut changed = false;
        let mut kept = false;
        let mut out = String::new();
        for line in t.lines() {
            if let Some(m) = line.strip_prefix("MimeType=") {
                let rest: Vec<&str> = m.split(';').filter(|s| !s.is_empty() && !l.iter().any(|x| *s == format!("x-scheme-handler/{x}"))).collect();
                if rest.len() != m.split(';').filter(|s| !s.is_empty()).count() { changed = true; }
                kept = !rest.is_empty();
                out.push_str("MimeType=");
                for r in rest { out.push_str(r); out.push(';'); }
                out.push('\n');
            } else { out.push_str(line); out.push('\n'); }
        }
        if changed { if kept { let _ = std::fs::write(&p, out); } else { let _ = std::fs::remove_file(&p); } }
    }
    let quote = |x: &String| format!("\"{}\"", x.chars().flat_map(|c| match c { '"' | '`' | '$' => vec!['\\', '\\', c], '\\' => vec!['\\'; 4], '%' => vec!['%', '%'], c => vec![c] }).collect::<String>());
    let t = format!("[Desktop Entry]\nType=Application\nName=Tinydroid\nNoDisplay=true\nExec={} --link %u\nMimeType={}\n", start.iter().map(quote).collect::<Vec<_>>().join(" "), l.iter().map(|n| format!("x-scheme-handler/{n};")).collect::<String>());
    if std::fs::create_dir_all(&d).and_then(|_| std::fs::write(format!("{d}/{mine}"), t)).is_err() { return vec![]; }
    known();
    l
}
pub fn release(data: &str, _names: &[String]) {
    // (the last two are what older versions have left)
    let mine = desktop(data);
    if let Some(d) = folder() { if [mine.as_str(), "tinydroid-links.desktop", "tinydroid-tautan.desktop"].iter().filter(|n| std::fs::remove_file(format!("{d}/{n}")).is_ok()).count() > 0 { known(); } }
    if let Some((_, p)) = DOOR.lock().unwrap().take() { let _ = std::fs::remove_file(p); }
}
/// Where the next one knocks
static DOOR: Mutex<Option<(UnixListener, String)>> = Mutex::new(None);
fn place(data: &str) -> String { format!("{data}/data/system/schemes.s") }
/// Names of sockets are short, those of folders need not be: go through the open folder.
fn short<T>(data: &str, f: impl FnOnce(&str) -> std::io::Result<T>) -> Option<T> { use std::os::fd::AsRawFd; let d = std::fs::File::open(format!("{data}/data/system")).ok()?; f(&format!("/proc/self/fd/{}/schemes.s", d.as_raw_fd())).ok() }
pub fn listen(data: &str) {
    let mut d = DOOR.lock().unwrap();
    if d.is_some() { return; }
    let _ = std::fs::remove_file(place(data));
    // nobody but this user may knock
    let old = unsafe { libc::umask(0o177) };
    let l = short(data, |p| UnixListener::bind(p));
    unsafe { libc::umask(old); }
    if let Some(l) = l { let _ = l.set_nonblocking(true); *d = Some((l, place(data))); }
}
/// Has somebody brought an address?
pub fn come() -> Option<String> {
    let d = DOOR.lock().unwrap();
    let (mut s, _) = d.as_ref()?.0.accept().ok()?;
    let _ = (s.set_nonblocking(false), s.set_read_timeout(Some(std::time::Duration::from_millis(300))));
    let mut b = vec![];
    let _ = (&mut s).take(9000).read_to_end(&mut b);
    let _ = s.write_all(b"ok");
    String::from_utf8(b).ok()
}
/// Bring one to the Tinydroid that has this folder. False: there is none.
pub fn send(data: &str, u: &str) -> bool {
    let Some(mut s) = short(data, |p| UnixStream::connect(p)) else { return false };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut b = [0u8; 2];
    s.write_all(u.as_bytes()).and_then(|_| s.shutdown(std::net::Shutdown::Write)).and_then(|_| s.read_exact(&mut b)).is_ok()
}
