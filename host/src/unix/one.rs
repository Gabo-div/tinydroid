//! The claim of the device (crate::one) on Linux: a lock (flock) on the folder with its data. Whoever gets to this folder finds the lock, by whichever name, user, namespace or container, and
//! nothing is written for it. The kernel lets go of it when the process ends, however it ends. It belongs to the open folder, which a process that replaces itself with the next app (`again`)
//! leaves open. A second lock (fcntl) belongs to the process and tells others which one that is. It goes when the process closes the same folder anywhere else: then only its number is missing.
use super::sock;
use crate::one::Claim;
use std::fs::File;
use std::io::{ErrorKind, Result};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::MetadataExt;
use std::sync::Mutex;

/// It stays open for as long as this process is the device
static HELD: Mutex<Option<File>> = Mutex::new(None);
/// Which file is that?
fn which(p: &str) -> Option<(u64, u64)> { std::fs::metadata(p).map(|m| (m.dev(), m.ino())).ok() }
fn second(kind: i32) -> libc::flock { libc::flock { l_type: kind as _, l_whence: libc::SEEK_SET as _, l_start: 0, l_len: 0, l_pid: 0 } }
/// Another process that has the second lock. 0: one that cannot be seen from here
fn other(f: &File) -> Option<i32> { let mut l = second(libc::F_WRLCK); (unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETLK, &mut l) } == 0 && l.l_type != libc::F_UNLCK as i16).then_some(l.l_pid) }
fn get(d: &str) -> Result<Claim> {
    let me = std::process::id() as i32;
    std::fs::create_dir_all(d)?;
    let here = which(d);
    // If this process has replaced itself, it has the folder open already, marked with its number
    let old = std::fs::read_dir("/proc/self/fd")?.flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok()).find(|s| which(&format!("/proc/self/fd/{s}")) == here && unsafe { libc::fcntl(*s, libc::F_GETOWN) } == me);
    let (f, c) = match old { Some(s) => { sock::alone(s); (unsafe { File::from_raw_fd(s) }, Claim::Heir) } None => (File::open(d)?, Claim::New) };
    f.try_lock()?;
    // (whoever passes on an open folder can mark it like that, and gives the same lock to all of them)
    if other(&f).is_some() { return Ok(Claim::Taken); }
    unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETOWN, me); libc::fcntl(f.as_raw_fd(), libc::F_SETLK, &second(libc::F_RDLCK)); }
    *HELD.lock().unwrap() = Some(f);
    Ok(c)
}
pub fn claim(d: &str) -> Claim { get(d).unwrap_or_else(|e| if e.kind() == ErrorKind::WouldBlock { Claim::Taken } else { Claim::Unknown(format!("{d}: {e}")) }) }
/// This process is about to replace itself, and keeps it.
pub fn keep() { if let Some(f) = &*HELD.lock().unwrap() { super::inherit(f.as_raw_fd()); } }
/// Nobody can take it away from a process that runs.
pub fn look() -> bool { true }
/// The process that has it, if one can see it from here
pub fn whose(d: &str) -> Option<i32> { other(&File::open(d).ok()?).filter(|p| *p > 0) }
/// Has the device started this process, with this same program? Or has a program of an app that it has started: those may start others, too.
pub fn child() -> bool { let file = |p: &str| which(&format!("/proc/{p}/exe")); file("self").is_some_and(|me| file(&std::os::unix::process::parent_id().to_string()) == Some(me)) }
