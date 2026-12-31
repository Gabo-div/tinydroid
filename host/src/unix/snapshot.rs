//! States of the whole device that have a name: `snapshot` in the shell of adb. A state is a copy of what lies in the folder of the device: its apps, accounts, settings and files. It is made,
//! and takes the place of what is there, between two apps: a process has just begun then, and nobody has any of these files open.
use crate::disk;
use std::fs::{self, File, Permissions};
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::sync::Mutex;

/// For the next process: "save <name>" or "load <name>"
const WISH: &str = "TINYDROID_SNAPSHOT";
/// The one wish that `ask` has just let through for adb, so an app cannot slip its own through `Sys.host`
static ALLOWED: Mutex<Option<String>> = Mutex::new(None);
/// What has come of it, for whoever waits for that
static SAID: Mutex<Option<Result<String, String>>> = Mutex::new(None);
/// What a state is made of
const PARTS: [&str; 2] = ["data", "storage"];
/// What stays with the device whatever state it takes on: its number, what it has counted, who the browser may answer to, and what it learns again by itself
const OWN: [&str; 7] = ["data/cache", "data/system/seed", "data/system/tally", "data/system/schemes", "data/system/warm", "data/system/places", "data/system/code-"];
fn own(p: &str) -> bool { OWN.iter().any(|k| p.starts_with(k)) || disk::shared(&format!("/{p}")) }
/// Whether numbers about the device may be sent is its own affair, too: a state from before must not turn that on again.
fn settings(state: &str, mine: &str) -> String { let own = |l: &&str| l.starts_with("stats"); state.lines().filter(|l| !own(l)).chain(mine.lines().filter(own)).map(|l| format!("{l}\n")).collect() }

fn good(name: &str) -> bool { name.len() <= 60 && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) }
fn at<T>(p: &Path, r: io::Result<T>) -> Result<T, String> { r.map_err(|e| format!("{}: {e}", p.display())) }

/// `snapshot` in the shell. None: the next process is to do it (`later`), and says there what has come of it ("done").
pub fn ask(data: &str, a: &[&str]) -> Result<Option<String>, String> {
    let d = Path::new(data);
    let all = d.join("snapshots");
    match a {
        ["list"] => {
            let mut l = super::fs::names(&all.to_string_lossy()).unwrap_or_default();
            l.retain(|n| good(n) && all.join(n).join("data").is_dir());
            l.sort();
            Ok(Some(l.iter().map(|n| format!("{n}\n")).collect()))
        }
        ["done"] => SAID.lock().unwrap().take().unwrap_or(Err("nothing was done, because something else was opened at the same time".into())).map(|s| Some(s + "\n")),
        ["save" | "load" | "delete", n] if !good(n) => Err(format!("a name has up to 60 letters, digits and ._- with a letter or digit first, not {n:?}")),
        ["load" | "delete", n] if !all.join(n).is_dir() => Err(format!("there is no {n:?}")),
        ["delete", n] => {
            let _one = alone(&all, false)?;
            let old = all.join(".old");
            clear(&old)?;
            at(&old, fs::rename(all.join(n), &old))?;
            clear(&old)?;
            Ok(Some(String::new()))
        }
        ["save" | "load", n] => {
            if let Some(k) = PARTS.iter().find(|k| fs::symlink_metadata(d.join(k)).is_ok_and(|m| m.file_type().is_symlink())) {
                return Err(format!("{k} is a link to somewhere else, and cannot be a part of a state"));
            }
            match mounted(&fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(), &fs::canonicalize(d).unwrap_or(d.into())) {
                Some(p) => Err(format!("{p} is mounted there from somewhere else, and cannot be a part of a state")),
                None => { *ALLOWED.lock().unwrap() = Some(format!("{} {n}", a[0])); Ok(None) }
            }
        }
        _ => Err("usage: snapshot save NAME, load NAME, delete NAME or list".into()),
    }
}
/// Something that the device wants (`Sys.host` in Java): is it for the next process? Only the wish that `ask` just let through for adb counts, once.
pub fn later(s: &str) -> bool {
    let Some(w) = s.strip_prefix("snapshot ") else { return false };
    let mut a = ALLOWED.lock().unwrap();
    if a.as_deref() != Some(w) { return false; }
    *a = None;
    std::env::set_var(WISH, w);
    true
}
/// This process has just begun. True: the device has another state now, as if it had been switched on with that.
pub fn turn(data: &str) -> bool {
    let d = Path::new(data);
    let wish = std::env::var(WISH).unwrap_or_default();
    std::env::remove_var(WISH);
    let settled = match settle(d) { Ok(s) => s, Err(e) => { eprintln!("snapshot: {e}"); false } };
    let Some((what, name)) = wish.split_once(' ').filter(|(w, n)| matches!(*w, "save" | "load") && good(n)) else { return settled };
    // programs of the app before this end now, and may still write
    for _ in 0..100 { if unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } < 0 { break; } std::thread::sleep(std::time::Duration::from_millis(20)); }
    let r = if what == "save" { save(d, name) } else { load(d, name) };
    eprintln!("snapshot: {}", r.as_ref().unwrap_or_else(|e| e));
    let new = what == "load" && r.is_ok();
    *SAID.lock().unwrap() = Some(r);
    settled || new
}

/// Something in the state that is only mounted there. It belongs to somebody else, who does not want it to be replaced or deleted.
fn mounted(info: &str, d: &Path) -> Option<String> {
    let d = d.to_string_lossy().replace('\\', "\\134").replace(' ', "\\040");
    info.lines().filter_map(|l| l.split(' ').nth(4)).find(|p| PARTS.iter().any(|k| Path::new(p).starts_with(Path::new(&d).join(k)))).map(String::from)
}
/// Several devices may have the folder with the states in common, and one of them at a time works there: until this file is closed.
fn alone(p: &Path, wait: bool) -> Result<File, String> {
    at(p, fs::create_dir_all(p))?;
    let f = at(p, File::open(p))?;
    if !wait && matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)) { return Err("another device works with them just now".into()); }
    at(p, f.lock())?;
    Ok(f)
}
/// Everything goes, whatever an app has done to the modes of its folders.
fn clear(p: &Path) -> Result<(), String> {
    super::watch::turn();
    let m = match fs::symlink_metadata(p) { Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()), r => at(p, r)? };
    if !m.is_dir() { return at(p, fs::remove_file(p)); }
    let _ = fs::set_permissions(p, Permissions::from_mode(0o700));
    for n in super::fs::names(&p.to_string_lossy()).unwrap_or_default() { clear(&p.join(n))?; }
    // (what is left has a name that is no UTF-8)
    at(p, fs::remove_dir(p).or_else(|_| fs::remove_dir_all(p)))
}
/// Times and modes as they are there. Times first, because an app may let nobody open its folder.
fn like(p: &Path, q: &Path) -> io::Result<()> { let m = fs::metadata(p)?; File::open(q)?.set_modified(m.modified()?)?; fs::set_permissions(q, m.permissions()) }
fn file(p: &Path, q: &Path) -> io::Result<()> {
    let mode = fs::metadata(p)?.permissions().mode();
    let shut = mode & 0o400 == 0;
    if shut { fs::set_permissions(p, Permissions::from_mode(mode | 0o400))?; }
    let r = fs::copy(p, q);
    if shut { let _ = fs::set_permissions(p, Permissions::from_mode(mode)); }
    disk::wrote(&q.to_string_lossy(), r? as usize, false);
    like(p, q)
}
/// A folder with all that is in it, which the device calls `name`. `mine`: only what stays with the device, and that needs no second copy.
fn copy(from: &Path, to: &Path, name: &str, mine: bool) -> Result<(), String> {
    at(to, fs::create_dir_all(to))?;
    // of a cache only the folder: a phone empties it whenever it likes, and most of it is in memory only
    if disk::cache(&format!("/{name}")) != Some(name.len() + 1) {
        for e in at(from, fs::read_dir(from))? {
            let e = at(from, e)?;
            let (p, q, name) = (e.path(), to.join(e.file_name()), format!("{name}/{}", e.file_name().to_string_lossy()));
            if own(&name) != mine && !(mine && name == "data/system") { continue; }
            let t = at(&p, e.file_type())?;
            if t.is_dir() { copy(&p, &q, &name, mine)?; continue; }
            // (a pipe or a socket is nothing without the program that has made it)
            at(&p, if t.is_symlink() { fs::read_link(&p).and_then(|l| symlink(l, &q)) } else if !t.is_file() { Ok(()) } else if mine { fs::hard_link(&p, &q).or_else(|_| file(&p, &q)) } else { file(&p, &q) })?;
        }
    }
    at(to, like(from, to))
}
/// It has got to the disk before anything else goes for its sake.
fn written(p: &Path) -> Result<(), String> { let f = at(p, File::open(p))?; at(p, if unsafe { libc::syncfs(f.as_raw_fd()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }) }

fn save(d: &Path, name: &str) -> Result<String, String> {
    let all = d.join("snapshots");
    let _one = alone(&all, true)?;
    let ([new, old, to], was) = ([".new", ".old", name].map(|n| all.join(n)), disk::disk());
    let r = clear(&new).and_then(|_| PARTS.iter().try_for_each(|k| copy(&d.join(k), &new.join(k), k, false))).and_then(|_| written(&new));
    if r.is_err() { let _ = clear(&new); }
    r?;
    clear(&old)?;
    if to.exists() {
        // swap in one step where Linux supports it, so a stop between two renames cannot lose the name
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).ok();
        let swapped = c(&new).zip(c(&to)).is_some_and(|(a, b)| unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE) == 0 });
        if swapped {
            if let Err(e) = clear(&new) { eprintln!("snapshot: {e}"); }
            return Ok(format!("saved {name}, {:.1} MB", (disk::disk() - was) as f64 / 1048576.));
        }
        at(&to, fs::rename(&to, &old))?;
    }
    at(&to, fs::rename(&new, &to))?;
    if let Err(e) = clear(&old) { eprintln!("snapshot: {e}"); }
    Ok(format!("saved {name}, {:.1} MB", (disk::disk() - was) as f64 / 1048576.))
}
fn load(d: &Path, name: &str) -> Result<String, String> {
    let all = d.join("snapshots");
    let _one = alone(&all, true)?;
    let (from, new, prefs) = (all.join(name), d.join(".new"), "data/system/prefs");
    let r = clear(&new).and_then(|_| copy(&d.join("data"), &new.join("data"), "data", true))
        .and_then(|_| PARTS.iter().try_for_each(|k| copy(&from.join(k), &new.join(k), k, false)))
        .and_then(|_| { let [state, mine] = [&new, d].map(|p| disk::text(p.join(prefs)).unwrap_or_default()); let s = settings(&state, &mine); if s == state { Ok(()) } else { at(&new, fs::write(new.join(prefs), s)) } })
        .and_then(|_| written(&new)).and_then(|_| at(&new, fs::rename(&new, d.join(".next"))));
    if r.is_err() { let _ = clear(&new); return Err(r.unwrap_err()); }
    if let Err(e) = settle(d) {
        rollback(d);
        return Err(e);
    }
    Ok(format!("loaded {name}"))
}
/// Put the device back as it was when `settle` could not finish inside `load`, so a later process does not carry it out silently.
fn rollback(d: &Path) {
    let [next, old] = [".next", ".before"].map(|n| d.join(n));
    for k in PARTS {
        let was = old.join(k);
        if was.exists() {
            let to = d.join(k);
            if to.exists() { let _ = fs::rename(&to, next.join(k)).or_else(|_| clear(&to).map_err(|_| io::Error::other(""))); }
            let _ = fs::rename(&was, &to);
        }
    }
    let _ = clear(&next);
    let _ = clear(&old);
}
/// A state that is ready takes the place of the one before. Whoever was interrupted there goes on the next time that the device begins. Returns whether a state was settled.
fn settle(d: &Path) -> Result<bool, String> {
    let [new, next, old] = [".new", ".next", ".before"].map(|n| d.join(n));
    clear(&new)?;
    let had = next.exists();
    if had {
        // the caches in memory belong to the state before: this number leads to them (`memory` in fs.rs)
        let _ = fs::remove_file(d.join(".ram"));
        at(&old, fs::create_dir_all(&old))?;
        for k in PARTS.iter().filter(|k| next.join(k).exists()) {
            let to = d.join(k);
            match fs::rename(&to, old.join(k)) { Err(e) if e.kind() != ErrorKind::NotFound => return at(&to, Err(e)), _ => {} }
            at(&to, fs::rename(next.join(k), &to))?;
        }
    }
    if let Err(e) = clear(&next) { eprintln!("snapshot: {e}"); }
    if let Err(e) = clear(&old) { eprintln!("snapshot: {e}"); }
    Ok(had)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    struct Device(PathBuf);
    impl Drop for Device { fn drop(&mut self) { let _ = clear(&self.0); } }
    impl Device {
        /// An app with its files, and what belongs to the device
        fn new(n: &str) -> Device {
            let d = Device(std::env::temp_dir().join(format!("tinydroid-snapshot-{n}-{}", std::process::id())));
            let _ = clear(&d.0);
            for (p, t) in [("data/app/a.apk", "an app"), ("data/user/0/a/files/note", "one"), ("data/user/0/a/files/shut/in", "it"), ("data/user/0/a/cache/x/picture", "seen once"), ("data/system/prefs", "fps=30\nstats=1\n"), ("data/system/seed", n), ("data/system/code-a.0", "made"), ("data/cache/x/facts", "learned"), ("storage/emulated/0/Download/book é", "text")] { d.put(p, t); }
            fs::create_dir_all(d.0.join("data/user/0/a/empty")).unwrap();
            symlink("../files/note", d.0.join("data/user/0/a/empty/link")).unwrap();
            symlink("/nowhere", d.0.join("data/user/0/a/files/dangling")).unwrap();
            for (p, m) in [("data/user/0/a/files/note", 0o600), ("data/user/0/a/files/shut", 0o500), ("data/user/0/a", 0o700)] { fs::set_permissions(d.0.join(p), Permissions::from_mode(m)).unwrap(); }
            d.age("data/app/a.apk"); d.age("data/user/0/a/files");
            d
        }
        fn put(&self, p: &str, t: &str) { let p = self.0.join(p); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, t).unwrap(); }
        fn age(&self, p: &str) { File::open(self.0.join(p)).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000)).unwrap(); }
        fn text(&self, p: &str) -> String { fs::read_to_string(self.0.join(p)).unwrap_or("-".into()) }
        fn names(&self, p: &str) -> String { let mut l: Vec<_> = fs::read_dir(self.0.join(p)).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); l.sort(); l.join(" ") }
        /// All that is in it, but for what stays with the device: names, modes, times, and what the files say
        fn all(&self) -> Vec<String> {
            fn go(p: &Path, n: String, v: &mut Vec<String>) {
                let m = fs::symlink_metadata(p).unwrap();
                if m.is_symlink() { return v.push(format!("{n} -> {}", fs::read_link(p).unwrap().display())); }
                v.push(format!("{n} {:o} {:?} {}", m.permissions().mode(), m.modified().unwrap(), if m.is_file() { fs::read_to_string(p).unwrap() } else { String::new() }));
                if m.is_dir() { for e in fs::read_dir(p).unwrap() { let e = e.unwrap(); let n = format!("{n}/{}", e.file_name().to_str().unwrap()); if !own(&n) && !n.contains("/cache/") { go(&e.path(), n, v); } } }
            }
            let mut v = vec![];
            for k in PARTS { go(&self.0.join(k), k.into(), &mut v); }
            v.sort();
            v
        }
        fn ask(&self, w: &str) -> Result<Option<String>, String> { ask(self.0.to_str().unwrap(), &w.split_whitespace().collect::<Vec<_>>()) }
    }

    #[test]
    fn a_state_comes_back() {
        let d = Device::new("back");
        let was = d.all();
        save(&d.0, "first").unwrap();
        assert_eq!((d.all(), d.names("snapshots"), d.names("snapshots/first")), (was.clone(), "first".into(), "data storage".into()));
        // nothing of a cache, but the folder is there
        assert_eq!((d.names("snapshots/first/data/user/0/a/cache"), d.names("snapshots/first/data/user/0/a"), d.names("snapshots/first/data"), d.names("snapshots/first/data/system")), ("".into(), "cache empty files".into(), "app system user".into(), "prefs".into()));
        fs::remove_file(d.0.join("data/app/a.apk")).unwrap();
        for (p, t) in [("data/app/b.apk", "another"), ("data/user/0/a/files/note", "two"), ("data/user/0/b/files/x", "x"), ("data/system/prefs", "fps=60\nstats=0\nstats-told=2\n"), ("data/system/code-b.0", "made later"), ("data/cache/x/facts", "learned more"), ("storage/emulated/0/Download/book é", "TEXT"), (".ram", "7")] { d.put(p, t); }
        load(&d.0, "first").unwrap();
        // what the device has said about statistics counts, not what the state says
        assert_eq!(d.text("data/system/prefs"), "fps=30\nstats=0\nstats-told=2\n");
        let prefs = |l: Vec<String>| l.into_iter().filter(|l| !l.starts_with("data/system/prefs")).collect::<Vec<_>>();
        assert_eq!(prefs(d.all()), prefs(was));
        assert_eq!(["data/system/seed", "data/system/code-a.0", "data/system/code-b.0", "data/cache/x/facts", "data/user/0/a/cache/x/picture", ".ram"].map(|p| d.text(p)).join("|"), "back|made|made later|learned more|-|-");
        assert_eq!(d.names("."), "data snapshots storage");
        // the state is a copy: what happens to the device later does not get into it
        d.put("data/app/a.apk", "a newer one");
        assert_eq!(d.text("snapshots/first/data/app/a.apk"), "an app");
    }
    #[test]
    fn another_device_stays_the_one_it_is() {
        let (a, b) = (Device::new("a"), Device::new("b"));
        save(&a.0, "first").unwrap();
        symlink(a.0.join("snapshots"), b.0.join("snapshots")).unwrap();
        a.put("data/system/seed", "changed");
        load(&b.0, "first").unwrap();
        assert_eq!((b.text("data/system/seed"), b.all()), ("b".into(), { load(&a.0, "first").unwrap(); a.all() }));
        fs::remove_file(b.0.join("snapshots")).unwrap();
    }
    #[test]
    fn whoever_was_interrupted_goes_on() {
        for n in 0..=6 {
            let (d, new) = (Device::new("half"), Device::new("next"));
            new.put("data/app/new.apk", "new");
            let want = new.all();
            fs::rename(&new.0, d.0.join(".next")).unwrap();
            let steps: [&dyn Fn(&Path) -> io::Result<()>; 6] = [&|d| fs::create_dir(d.join(".before")), &|d| fs::rename(d.join("data"), d.join(".before/data")), &|d| fs::rename(d.join(".next/data"), d.join("data")), &|d| fs::rename(d.join("storage"), d.join(".before/storage")), &|d| fs::rename(d.join(".next/storage"), d.join("storage")), &|d| fs::remove_dir(d.join(".next"))];
            for s in &steps[..n] { s(&d.0).unwrap(); }
            settle(&d.0).unwrap();
            assert_eq!((d.all(), d.names(".")), (want, "data storage".into()), "after {n} steps");
        }
        // and one that had not copied everything yet has changed nothing
        let d = Device::new("begun");
        let was = d.all();
        d.put(".new/data/app/a.apk", "half of");
        settle(&d.0).unwrap();
        assert_eq!((d.all(), d.names(".")), (was, "data storage".into()));
    }
    #[test]
    fn what_fails_changes_nothing() {
        let d = Device::new("fails");
        save(&d.0, "first").unwrap();
        d.put("data/user/0/a/files/note", "two");
        let was = d.all();
        // something that is no folder is in the way of one, whoever this user is
        fs::create_dir(d.0.join("snapshots/bad")).unwrap();
        fs::write(d.0.join("snapshots/bad/data"), "").unwrap();
        assert!(load(&d.0, "bad").unwrap_err().contains("snapshots/bad/data: "));
        assert_eq!((d.all(), d.names(".")), (was, "data snapshots storage".into()));
        fs::rename(d.0.join("storage"), d.0.join("elsewhere")).unwrap();
        assert!(save(&d.0, "first").unwrap_err().contains("/storage: "));
        assert_eq!((d.text("snapshots/first/data/user/0/a/files/note"), d.names("snapshots"), d.names("snapshots/first")), ("one".into(), "bad first".into(), "data storage".into()));
    }
    #[test]
    fn what_can_be_said() {
        let d = Device::new("says");
        assert_eq!(d.ask("list"), Ok(Some("".into())));
        for n in ["b", "a.1_2-x"] { assert_eq!(d.ask(&format!("save {n}")), Ok(None)); save(&d.0, n).unwrap(); }
        // one with this name takes the place of the older one
        d.put("data/user/0/a/files/note", "two");
        save(&d.0, "b").unwrap();
        assert_eq!((d.ask("list"), d.text("snapshots/b/data/user/0/a/files/note"), d.names("snapshots")), (Ok(Some("a.1_2-x\nb\n".into())), "two".into(), "a.1_2-x b".into()));
        assert_eq!((d.ask("load b"), d.ask("delete b"), d.ask("list")), (Ok(None), Ok(Some("".into())), Ok(Some("a.1_2-x\n".into()))));
        for w in ["load b", "delete b"] { assert_eq!(d.ask(w), Err("there is no \"b\"".into())); }
        let long = "x".repeat(61);
        for n in ["../b", ".new", "a/b", "-b", "é", "..", &long] { for w in ["save", "load", "delete"] { assert!(d.ask(&format!("{w} {n}")).unwrap_err().starts_with("a name has "), "{w} {n}"); } }
        for w in ["", "save", "load", "delete", "save a b", "list a", "other"] { assert!(d.ask(w).unwrap_err().starts_with("usage: snapshot "), "{w}"); }
        assert!(d.ask("done").unwrap_err().starts_with("nothing was done"));
        assert_eq!(d.names("snapshots"), "a.1_2-x");
        // an app cannot send its own snapshot wish through Sys.host
        assert!(!later("snapshot save ../../evil"));
        assert!(!later("snapshot save a\0b"));
        assert_eq!(d.ask("save c"), Ok(None));
        assert!(!later("snapshot save d"));
        assert_eq!(d.ask("save c"), Ok(None));
        assert!(later("snapshot save c"));
        assert!(!later("snapshot save c"));
        std::env::remove_var(WISH);
    }
    #[test]
    fn unreadable_and_linked_and_failed_settle() {
        let d = Device::new("edge");
        d.put("data/user/0/a/files/secret", "hidden");
        let p = d.0.join("data/user/0/a/files/secret");
        fs::set_permissions(&p, Permissions::from_mode(0o000)).unwrap();
        save(&d.0, "locked").unwrap();
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0);
        fs::remove_file(&p).unwrap();
        load(&d.0, "locked").unwrap();
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0);
        fs::set_permissions(&p, Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "hidden");
        // failed settle inside load rolls back and deletes .next
        d.put("data/user/0/a/files/note", "current");
        let was = d.all();
        fs::write(d.0.join(".before"), "in the way").unwrap();
        assert!(load(&d.0, "locked").is_err());
        assert!(!d.0.join(".next").exists());
        assert_eq!(d.all(), was);
        // symlinked storage is refused
        let alt = d.0.join("elsewhere");
        fs::rename(d.0.join("storage"), &alt).unwrap();
        symlink(&alt, d.0.join("storage")).unwrap();
        assert!(d.ask("save linked").unwrap_err().contains("link"));
        assert!(d.ask("load locked").unwrap_err().contains("link"));
    }
    #[test]
    fn what_is_mounted() {
        let l = |p: &str| format!("22 1 8:2 / / rw - ext4 /dev/sda2 rw\n36 22 8:2 /home/a {p} rw,noatime master:1 - ext4 /dev/sda2 rw\n");
        for (d, p, there) in [("/data", "/data", false), ("/data", "/data/snapshots", false), ("/data", "/data/data", true), ("/data", "/data/storage/emulated/0/Download", true), ("/data", "/data/database", false), ("/", "/data", true), ("/my data", "/my\\040data/storage", true)] {
            assert_eq!(mounted(&l(p), Path::new(d)).is_some(), there, "{d} {p}");
        }
    }
}
