//! A device that stands still begins anew by itself. One thread does everything in turn here: the app, the picture, fingers, adb. If something in it never comes to its end, nobody gets an
//! answer any more, and only somebody else can notice. Windows has one who does, too, and asks the user (`watch` in win/mod.rs). A device on Linux often has nobody in front of it.
use super::page;
use std::ffi::c_char;
use std::sync::atomic::*;
use std::time::{Duration, Instant};
use tinydroid_core::tr;

/// Goes up with every turn of the loop.
static BEAT: AtomicU32 = AtomicU32::new(0);
pub fn turn() { BEAT.fetch_add(1, Ordering::Relaxed); }
/// So many seconds without a turn are too many. No honest work takes more than one or two. TINYDROID_PATIENCE says something else, for tests; 0: nobody looks, for whoever stops it in a debugger
const LONG: u32 = 30;
/// How often somebody looks in that time. Only looks count, and no clock: whoever goes on after a pause of the whole process or computer has missed one.
const LOOKS: u32 = 6;
/// The device ends, and nobody has to look any more.
static END: AtomicBool = AtomicBool::new(false);
pub fn end() { END.store(true, Ordering::Relaxed); }
/// The next process is on its way, whatever still breaks in this one
static OVER: AtomicBool = AtomicBool::new(false);
pub fn over() -> bool { OVER.load(Ordering::Relaxed) }

/// Texts as the kernel wants them, in memory of their own: what is in the heap may be packed, and whoever has the lock for that may be the one that stands still.
fn list(v: impl Iterator<Item = Vec<u8>>) -> *const *mut u8 {
    let v: Vec<_> = v.collect();
    let mut at = (v.len() + 1) * 8;
    let p = page::own(at + v.iter().map(|s| s.len() + 1).sum::<usize>());
    if p.is_null() { return std::ptr::null(); }
    for (i, s) in v.iter().enumerate() { unsafe { (p as *mut *mut u8).add(i).write(p.add(at)); p.add(at).copy_from(s.as_ptr(), s.len()); } at += s.len() + 1; }
    p as *const *mut u8
}
/// `args`, `vars`: arguments and environment of the next process, ready before anything goes wrong
struct Watch { main: libc::pthread_t, long: u32, args: *const *mut u8, vars: *const *mut u8, since: Instant, age: f64 }
unsafe impl Send for Watch {}
/// Digits of the age, which is only known at the end
const AGE: usize = 10;

/// From now on somebody looks. `app`: what is open here, "" is the home screen; `args`: what every process of this device is started with; `age`: of the device, in s
pub fn begin(app: &str, args: &[String], age: f64) {
    // (programs that have ended with the process before this one, such as its browser: nobody has taken note)
    while unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } > 0 {}
    let long = if cfg!(feature = "trace") { std::env::var("TINYDROID_PATIENCE").ok().and_then(|v| v.parse().ok()).unwrap_or(LONG) } else { LONG };
    if long == 0 { return; }
    let own = ["/proc/self/exe", "--age", &"0".repeat(AGE), "--open", app].map(String::from);
    let says = [tr!("The app got stuck and was opened again."), tr!("The app got stuck.")].map(|t| format!("{}=9000 {t}", crate::SAY).into_bytes());
    let vars = std::env::vars_os().filter(|v| v.0 != crate::SAY).map(|(k, v)| [k.as_encoded_bytes(), v.as_encoded_bytes()].join(&b'='));
    page::lone(watch, Watch { main: unsafe { libc::pthread_self() }, long, args: list(own.iter().chain(args).map(|s| s.as_bytes().to_vec())), vars: list(says.into_iter().chain(vars)), since: Instant::now(), age });
}
fn watch(w: Watch) {
    let (mut last, mut still, mut good) = (0, 0, 0u32);
    while !END.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_secs(w.long as u64) / LOOKS);
        let b = BEAT.load(Ordering::Relaxed);
        if b != last { (last, still) = (b, 0); good = good.saturating_add(1); continue; }
        still += 1;
        if still < LOOKS || !heard() { continue; }
        say(format_args!("no turn of the device for {} seconds, at\n", w.long));
        unsafe {
            OVER.store(true, Ordering::Relaxed);
            // who stands still says himself where. He may have any lock, so nobody waits until he is done
            let mut s: libc::sigaction = std::mem::zeroed();
            s.sa_sigaction = here as *const () as usize;
            s.sa_flags = libc::SA_RESTART;
            libc::sigaction(libc::SIGUSR1, &s, std::ptr::null_mut());
            libc::pthread_kill(w.main, libc::SIGUSR1);
        }
        std::thread::sleep(Duration::from_secs(1));
        // it may have got on just now
        if BEAT.load(Ordering::Relaxed) != b || END.load(Ordering::Relaxed) { OVER.store(false, Ordering::Relaxed); continue; }
        next(&w, good >= LOOKS);
    }
}
extern "C" fn here(_: i32) { unsafe { page::callers(); } }
/// Everything goes but the claim on the folder with the data. (What was written is with the kernel, and other programs that belong to this one end with their pipes.)
/// `again`: with the same app. One that has not even run for as long as it stood still gives way to the home screen, or it would come back for ever.
fn next(w: &Watch, again: bool) -> ! {
    say(format_args!("the device begins anew\n"));
    unsafe {
        libc::syscall(libc::SYS_close_range, 3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC);
        super::one::keep();
        super::fs::keep();
        if !w.args.is_null() && !w.vars.is_null() {
            let (mut t, age, app) = ((w.age + w.since.elapsed().as_secs_f64()) as u64, *w.args.add(2), *w.args.add(4));
            for k in (0..AGE).rev() { age.add(k).write(b'0' + (t % 10) as u8); t /= 10; }
            if !again { app.write(0); }
            // (of two words with the same name the first one counts)
            libc::execve(*w.args as *const c_char, w.args as *const *const c_char, w.vars.add((*app == 0) as usize) as *const *const c_char);
        }
    }
    page::die("it could not\n")
}
/// Does anybody read what this process prints? If not (a terminal that was stopped, a pipe that is full) it waits for him, and the next process would do the same.
fn heard() -> bool { let mut f = [1, 2].map(|fd| libc::pollfd { fd, events: libc::POLLOUT, revents: 0 }); unsafe { libc::poll(f.as_mut_ptr(), 2, 0); } f.iter().all(|f| f.revents != 0) }
/// Without the heap, and without the lock for the error output
fn say(f: std::fmt::Arguments) { use std::io::Write; let mut b = [0u8; 100]; let mut w = &mut b[..]; let _ = w.write_fmt(f); let n = 100 - w.len(); page::tell(&b[..n]); }
