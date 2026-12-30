// Some texts follow Android (Apache-2.0), see NOTICE
//! The Android Debug Bridge. What is a daemon, a shell and two hundred programs on a phone is a
//! few files here: this one speaks the protocol, `sync` moves files, `sh` is the shell, `cmds` and
//! `droid` have its commands. Nothing of it knows sockets: bytes come in by `feed` and wait in `out`.
//!
//! Whatever takes time is a future that is polled after every turn of the device. There is one
//! thread, so the device lies in `Cx` while the futures are looked after, and only then. Every
//! stream has a pipe with little room in each direction: large answers are made as they are sent.
pub mod cmds;
pub mod droid;
pub mod exec;
pub mod kin;
pub mod log;
pub mod record;
pub mod scrcpy;
pub mod sh;
pub mod sync;
use crate::machine::Machine;
use crate::vfs::SELF;
use crate::vm::Vm;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::task::{Context, Poll, Waker};

pub type Job = Pin<Box<dyn Future<Output = ()>>>;
pub const ROOT: u32 = 0;
pub const SHELL: u32 = 2000;
/// The command that says what Tinydroid adds to the shell
pub const HELP: &str = "help";
/// What `am instrument` says before its end (`Cx::hear`): the next process is to do it; it has begun here.
const NEXT: i32 = -2;
const BEGUN: i32 = -3;
/// What the virtual machine keeps for us while ADB is on.
#[derive(Default)]
pub struct Side { pub log: log::Ring, /* the number of the last question to Java */ asked: u32, pub said: Vec<(u32, i32, String, String)>, /* who hears something before he has his answer, for as long as he waits */ live: Vec<(u32, Weak<RefCell<Vec<u8>>>)>, /* what apps have started, and what the shell has let go on beside itself */ pub jobs: Vec<exec::Proc>, asides: Vec<exec::Aside>, casts: Vec<Weak<scrcpy::Cast>>, /* ports that somebody has called from outside, and until when (ns) whoever listened there beside the app before this one is awaited */ called: Vec<(u16, u64)> }
impl Side { pub fn tell(&mut self, id: u32, b: &[u8]) { if let Some(l) = self.live.iter().find(|l| l.0 == id).and_then(|l| l.1.upgrade()) { l.borrow_mut().extend(b); } } }

pub struct Shared { m: Cell<*mut Machine>, vm: Cell<*mut Vm>, /* questions to Java that the process of an app has, else None */ own: RefCell<Option<VecDeque<String>>>, /* nobody waits for the job who could ask Java for it */ loose: Cell<bool>, moved: Cell<bool>, wake: Cell<u64>, shut: RefCell<Vec<i32>>, /* its number, and whose child it is */ pid: Cell<(u32, u32)>, /* one that goes on beside a shell: its words, and since when it runs (1/100 s) */ line: RefCell<(Vec<String>, u64)>, /* signals that its programs hold back, and those that they do not hear */ mask: Cell<(u64, u64)>, leaving: Cell<bool>, /* a job that the process of an app has, but not in its own name: UiAutomation speaks for the shell */ shell: Cell<bool>, /* the job at hand goes on in the next process, with these words */ follow: RefCell<Option<Vec<String>>>, /* bytes that went where nobody waits, since the last turn */ lot: Cell<usize>, /* the terminal of a job that native code has started, the group that it belongs to there, and a signal for its program */ tty: RefCell<Option<Rc<crate::pty::Pty>>>, group: Cell<u32>, sig: Cell<u8>, /* how many programs of it have the terminal */ busy: Cell<u32>, /* it is one program and nothing else, which hears signals itself: those on their way to it, and those that it has been sent */ real: Cell<bool>, hits: Cell<u64>, sent: Cell<u64>, /* what its program has open beyond the first three: which one and what it is (Program::more), and where it leads */ more: RefCell<Vec<(String, sh::Io)>>, /* whoever waits for an answer of Java, or for the app to take in what he has sent it, has one of these */ asks: Rc<()> }
#[derive(Clone)]
pub struct Cx(Rc<Shared>);
#[allow(clippy::mut_from_ref)]
impl Cx {
    /// The device. This must not be kept over an `await`.
    pub fn m(&self) -> &mut Machine { unsafe { &mut *self.0.m.get() } }
    pub fn vm(&self) -> &mut Vm { let v = self.0.vm.get(); if v.is_null() { &mut self.m().vm } else { unsafe { &mut *v } } }
    /// Does an app run this, and not somebody at the other end of adb?
    pub fn app(&self) -> bool { self.0.own.borrow().is_some() && !self.0.shell.get() }
    /// Whom a new shell belongs to: the app that starts it, or adb
    pub fn uid(&self) -> u32 { if self.app() { self.vm().ext.uid() } else { SHELL } }
    /// This is done by the system and not by whoever has the shell: files that are closed to him are open for it.
    pub fn system<T>(&self, f: impl FnOnce(&mut Vm) -> T) -> T { let w = self.vm().ext.files.watch.clone(); let was = w.shell.replace(false); let r = f(self.vm()); w.shell.set(was); r }
    /// `run-as`: all of this is done in the name of an app.
    pub async fn named<T>(&self, app: &str, f: impl Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        poll_fn(|w| { let u = self.vm().ext.files.watch.clone(); let was = u.user.replace(Some(app.into())); let r = f.as_mut().poll(w); u.user.replace(was); r }).await
    }
    pub fn moved(&self) { self.0.moved.set(true); }
    /// It is worth to look again at this time (ns; 0: at once, but after the device had a turn).
    pub fn again(&self, at: u64) { self.0.wake.set(self.0.wake.get().min(at)); }
    /// Is this process about to be replaced by one with another app?
    pub fn leaving(&self) -> bool { self.0.leaving.get() }
    /// Wait until there is an answer.
    pub async fn until<T>(&self, mut f: impl FnMut() -> Option<T>) -> T { poll_fn(|_| match f() { Some(v) => { self.moved(); Poll::Ready(v) } None => Poll::Pending }).await }
    pub async fn sleep(&self, ns: u64) {
        let at = self.vm().host.now().saturating_add(ns);
        poll_fn(|_| if self.vm().host.now() >= at || self.leaving() { self.moved(); Poll::Ready(()) } else { self.0.wake.set(self.0.wake.get().min(at)); Poll::Pending }).await
    }
    /// The answer to this command comes from another process, which is about to take the place of this one: `droid::follow` goes on there with these words.
    pub async fn follow(&self, words: Vec<String>) -> i32 {
        *self.0.follow.borrow_mut() = Some(words);
        let end = self.vm().host.now() + 10_000_000_000;
        while !self.leaving() { if self.vm().host.now() > end { return 1; } self.sleep(20_000_000).await; }
        std::future::pending().await
    }
    /// Let the device have a turn.
    pub async fn turn(&self) { let mut n = 0; poll_fn(|_| { n += 1; self.0.wake.set(0); if n > 1 { Poll::Ready(()) } else { Poll::Pending } }).await }
    /// So much was written, or read, without a wait: a turn for the device after each MiB
    pub async fn lot(&self, n: usize) { let n = self.0.lot.get() + n; self.0.lot.set(if n >= 1 << 20 { 0 } else { n }); if n >= 1 << 20 { self.turn().await; } }
    /// Ask the Java side; it answers with an exit code, output and complaints.
    pub async fn java(&self, a: &[String]) -> (i32, String, String) { let (id, _asks) = (self.number(), self.0.asks.clone()); self.ask(id, a).await }
    /// Does somebody wait for what comes in a moment?
    fn asks(&self) -> bool { Rc::strong_count(&self.0.asks) > 1 }
    /// The same for something that takes long: what it says until then goes to `out` at once. The last one: has there been anything? If this process is about to be replaced
    /// and there is no answer yet, the code is -1 for what has begun already, and NEXT for what has not.
    pub async fn hear(&self, a: &[String], out: &sh::Io) -> (i32, String, String, bool) {
        let (id, live, mut asks) = (self.number(), Rc::new(RefCell::new(vec![])), Some(self.0.asks.clone()));
        if let Some(s) = &mut self.vm().ext.adb { s.live.retain(|l| l.1.strong_count() > 0); s.live.push((id, Rc::downgrade(&live))); }
        let (mut end, mut any): (Pin<Box<dyn Future<Output = _> + '_>>, _) = (Box::pin(self.ask(id, a)), false);
        loop {
            let r = poll_fn(|w| match end.as_mut().poll(w) { Poll::Ready(r) => Poll::Ready(Some(r)), _ if self.leaving() => Poll::Ready(Some((if asks.is_some() { NEXT } else { -1 }, String::new(), String::new()))), _ if !live.borrow().is_empty() => { self.moved(); Poll::Ready(None) } _ => Poll::Pending }).await;
            let b = std::mem::take(&mut *live.borrow_mut());
            if !b.is_empty() { any = true; out.write(self, &b).await; }
            match r { Some((BEGUN, ..)) => (asks, end) = (None, Box::pin(self.said(id))), Some((c, o, e)) => return (c, o, e, any), None => {} }
        }
    }
    /// Those of all connections count together, or somebody would hear what another one has asked.
    fn number(&self) -> u32 { let s = self.vm().ext.adb.get_or_insert_with(Default::default); s.asked += 1; s.asked }
    async fn ask(&self, id: u32, a: &[String]) -> (i32, String, String) {
        if self.0.own.borrow().is_some() && !self.0.loose.get() {
            if let Some(q) = &mut *self.0.own.borrow_mut() { q.push_back(format!("{id}\u{1}{}", a.join("\u{1}"))); }
            crate::natives::io::wake_io(self.vm());
            // a thread can run again, though all of them slept when the device was asked last
            self.moved();
            return self.said(id).await;
        }
        // another app has just been opened: its process is there before the Java side is
        let end = self.vm().host.now() + 10_000_000_000;
        while self.vm().ext.fw.main_looper == 0 && self.vm().host.now() < end && !self.leaving() { self.sleep(10_000_000).await; }
        let vm = self.vm();
        let l = vm.ext.fw.main_looper;
        if l == 0 { return (1, String::new(), "the device is still starting\n".into()); }
        let r = vm.str_new(&format!("{id}\u{1}{}", a.join("\u{1}")));
        let g = vm.global(r);
        vm.ext.fw.loopers[l as usize].cbs.push_back(crate::fw::os::Cb::Call(g, "Ltinydroid/Adb;", "run(Ljava/lang/String;)V", vec![]));
        crate::fw::os::wake_looper(vm, l);
        self.moved();
        if !self.0.loose.get() { return self.said(id).await; }
        // the main thread may be the one that waits for the end of this
        let end = self.vm().host.now() + 5_000_000_000;
        let (mut said, mut late) = (Box::pin(self.said(id)), Box::pin(self.sleep(end - self.vm().host.now())));
        poll_fn(|w| if let Poll::Ready(r) = said.as_mut().poll(w) { Poll::Ready(r) } else if late.as_mut().poll(w).is_ready() { Poll::Ready((1, String::new(), "nobody answers\n".into())) } else { Poll::Pending }).await
    }
    async fn said(&self, id: u32) -> (i32, String, String) { self.until(|| { let s = &mut self.vm().ext.adb.as_mut()?.said; let i = s.iter().position(|x| x.0 == id)?; let x = s.remove(i); Some((x.1, x.2, x.3)) }).await }
}

/// Bytes on their way. `shut`: nobody writes any more, `gone`: nobody reads any more. `asked`: is somebody in the device still to answer to what has come through it? None: whoever writes waits for no answer.
#[derive(Default)]
pub struct Pipe { pub q: RefCell<VecDeque<u8>>, pub shut: Cell<bool>, pub gone: Cell<bool>, asked: Cell<Option<bool>> }
pub const ROOM: usize = 32 << 10;
impl Pipe {
    /// False if nobody wants it.
    pub async fn write(&self, cx: &Cx, b: &[u8]) -> bool {
        for c in b.chunks(ROOM) {
            cx.until(|| if self.gone.get() || self.q.borrow().len() < ROOM { Some(()) } else { None }).await;
            if self.gone.get() { return false; }
            self.q.borrow_mut().extend(c);
        }
        !self.gone.get()
    }
    /// At most n bytes, at least one; nothing at the end.
    pub async fn read(&self, cx: &Cx, n: usize) -> Vec<u8> {
        cx.until(|| if self.shut.get() || !self.q.borrow().is_empty() { Some(()) } else { None }).await;
        let mut q = self.q.borrow_mut();
        let k = n.min(q.len());
        let r = q.drain(..k).collect();
        if q.is_empty() && q.capacity() > ROOM { *q = VecDeque::new(); }
        r
    }
    /// Exactly n bytes, or None if they do not come.
    pub async fn exact(&self, cx: &Cx, n: usize) -> Option<Vec<u8>> {
        let mut v = Vec::with_capacity(n);
        while v.len() < n { let b = self.read(cx, n - v.len()).await; if b.is_empty() { return None; } v.extend(b); }
        Some(v)
    }
}

/// An open file of the device. It closes by itself.
pub struct File { cx: Cx, pub fd: i32 }
impl Drop for File { fn drop(&mut self) { self.cx.0.shut.borrow_mut().push(self.fd); } }
impl File {
    pub fn open(cx: &Cx, p: &str, flags: i32, mode: u32) -> Result<File, i32> { if cmds::inner(cx, p) { return Err(13); } crate::a64::proc::open_path(cx.vm(), p, flags, mode).map(|fd| File { cx: cx.clone(), fd }) }
    pub fn read(&self, at: u64, b: &mut [u8]) -> Result<usize, i32> { let vm = self.cx.vm(); let h = &mut vm.host; vm.ext.files.read(self.fd, b, Some(at), &mut |b| h.random(b)).map(|n| n.unwrap_or(0)) }
    pub fn write(&self, at: u64, b: &[u8]) -> Result<usize, i32> { self.cx.vm().ext.files.write(self.fd, b, Some(at)) }
    pub fn size(&self) -> u64 { self.cx.vm().ext.files.fstat(self.fd).map_or(0, |s| s.size) }
    /// Close it now: what comes next wants the file complete.
    pub fn close(self) { let _ = self.cx.vm().ext.files.close(self.fd); std::mem::forget(self); }
}

const CNXN: u32 = 0x4e58_4e43;
const OPEN: u32 = 0x4e45_504f;
const OKAY: u32 = 0x5941_4b4f;
const WRTE: u32 = 0x4554_5257;
const CLSE: u32 = 0x4553_4c43;
/// From this version on nobody looks at checksums.
const VERSION: u32 = 0x0100_0001;
/// The most data in one message to us
const MAX: usize = 64 << 10;
/// What takes the place of a debugger: tools that look for one find none, and go on
pub const NO_JDWP: &str = "Tinydroid has no debugger (JDWP)";
const FEATURES: &str = "shell_v2,cmd,stat_v2,ls_v2,fixed_push_mkdir,fixed_push_symlink_timestamp,abb_exec";

struct Stream { id: u32, peer: u32, rx: Rc<Pipe>, owe: bool, tx: Rc<Pipe>, busy: bool, job: Option<Job>, /* the second version of the protocol for shells */ v2: bool, follow: Option<Vec<String>>, /* it leads to a socket: what has come for that is delivered, even if the other side has closed already */ door: bool, over: bool }
/// `adb reverse`: who connects to `at` in the device gets a connection to `to` on the side of the adb server
struct Rev { at: String, to: String, fd: i32 }
/// One adb server that talks to us.
pub struct Conn { cx: Cx, pub out: Vec<u8>, head: Vec<u8>, left: usize, cmd: (u32, u32, u32), body: Vec<u8>, up: bool, ver: u32, max: usize, streams: Vec<Stream>, last: u32, /* asked for while the device was on its way to another app: who, and what */ later: Vec<(u32, Vec<u8>)>, rev: Vec<Rev>, pub dead: bool }

impl Conn {
    pub fn new() -> Conn {
        let s = Shared { m: Cell::new(std::ptr::null_mut()), vm: Cell::new(std::ptr::null_mut()), own: Default::default(), loose: Default::default(), moved: Cell::new(false), wake: Cell::new(u64::MAX), shut: Default::default(), pid: Default::default(), line: Default::default(), mask: Default::default(), leaving: Cell::new(false), shell: Cell::new(false), follow: Default::default(), lot: Cell::new(0), tty: Default::default(), group: Cell::new(4321), sig: Default::default(), busy: Default::default(), real: Default::default(), hits: Default::default(), sent: Default::default(), more: Default::default(), asks: Default::default() };
        Conn { cx: Cx(Rc::new(s)), out: vec![], head: vec![], left: 0, cmd: (0, 0, 0), body: vec![], up: false, ver: VERSION, max: 4096, streams: vec![], last: 0, later: vec![], rev: vec![], dead: false }
    }
    /// A connection that another process has made. `s` comes from `state`.
    pub fn resume(s: &str) -> Option<Conn> {
        let (s, part) = s.split_once('+').unwrap_or((s, ""));
        let mut going = s.split('_');
        let s = going.next()?;
        let numbers = |s: &str| s.split('/').filter_map(|x| x.parse().ok()).collect::<Vec<u32>>();
        let (mut c, v) = (Conn::new(), numbers(s));
        (c.ver, c.max, c.last, c.up) = (*v.first()?, *v.get(1)? as usize, *v.get(2)?, true);
        for s in going {
            let (s, w) = s.split_once(':').unwrap_or((s, ""));
            if s == "r" { let t = String::from_utf8(unhex(w)?).ok()?; let (at, to) = t.split_once(';')?; c.rev.push(Rev { at: at.into(), to: to.into(), fd: -1 }); continue; }
            if let [peer] = numbers(s)[..] { c.later.push((peer, unhex(w)?)); continue; }
            let ([id, peer, how], (rx, tx)) = (numbers(s)[..].try_into().ok()?, <(Rc<Pipe>, Rc<Pipe>)>::default());
            let (w, came) = w.split_once(':').unwrap_or((w, ""));
            rx.q.borrow_mut().extend(unhex(came)?);
            let words: Vec<String> = if w.is_empty() { vec![] } else { String::from_utf8(unhex(w)?).ok()?.split('\u{1}').map(String::from).collect() };
            let door = words.first().is_some_and(|w| w == scrcpy::GOES_ON);
            let j = droid::follow(c.cx.clone(), how & 1 != 0, words, rx.clone(), tx.clone());
            c.streams.push(Stream { id, peer, rx, owe: how & 4 != 0, tx, busy: how & 2 != 0, job: Some(Box::pin(j)), v2: how & 1 != 0, follow: None, door, over: false });
        }
        if let Some((n, d)) = part.split_once(':') {
            let d = unhex(d)?;
            match numbers(n)[..] { [a, b, x, left] => { c.cmd = (a, b, x); c.left = left as usize; c.body = d; } _ => c.head = d }
        }
        Some(c)
    }
    /// What the next process has to know; None if the connection cannot go on there.
    pub fn state(&self) -> Option<String> {
        // a command that has only come in part is for the next process, and that has to be told what there is of it
        let part = if self.left > 0 { &self.body } else { &self.head };
        // and so are bytes for a stream that goes on, if nobody has read them yet
        let come = self.streams.iter().filter(|t| t.follow.is_some()).map(|t| t.rx.q.borrow().len()).sum::<usize>();
        if !self.up || self.dead || !self.out.is_empty() || part.len() + come + self.later.iter().map(|l| l.1.len()).sum::<usize>() > 4 << 10 { return None; }
        let mut s = format!("{}/{}/{}", self.ver, self.max, self.last);
        for t in &self.streams { if let Some(w) = &t.follow { s.push_str(&format!("_{}/{}/{}:", t.id, t.peer, t.v2 as u8 | (t.busy as u8) << 1 | (t.owe as u8) << 2)); for b in w.join("\u{1}").bytes() { s.push_str(&format!("{b:02x}")); } let q = t.rx.q.borrow(); if !q.is_empty() { s.push(':'); } for b in &*q { s.push_str(&format!("{b:02x}")); } } }
        for r in &self.rev { s.push_str("_r:"); for b in format!("{};{}", r.at, r.to).bytes() { s.push_str(&format!("{b:02x}")); } }
        for (a, w) in &self.later { s.push_str(&format!("_{a}:")); for b in w { s.push_str(&format!("{b:02x}")); } }
        if self.left > 0 { s.push_str(&format!("+{}/{}/{}/{}:", self.cmd.0, self.cmd.1, self.cmd.2, self.left)); } else if !part.is_empty() { s.push_str("+:"); }
        for b in part { s.push_str(&format!("{b:02x}")); }
        Some(s)
    }
    fn send(&mut self, cmd: u32, a: u32, b: u32, d: &[u8]) {
        let sum = if cmd == CNXN || self.ver < VERSION { d.iter().fold(0u32, |x, y| x.wrapping_add(*y as u32)) } else { 0 };
        for v in [cmd, a, b, d.len() as u32, sum, !cmd] { self.out.extend(v.to_le_bytes()); }
        self.out.extend_from_slice(d);
    }
    /// How much may come in now?
    pub fn hungry(&self) -> bool { self.out.len() < 256 << 10 }
    pub fn feed(&mut self, m: &mut Machine, mut d: &[u8]) {
        while !d.is_empty() && !self.dead {
            if self.left == 0 {
                let k = d.len().min(24 - self.head.len());
                self.head.extend_from_slice(&d[..k]);
                d = &d[k..];
                if self.head.len() < 24 { return; }
                let w = |i: usize| u32::from_le_bytes(self.head[i * 4..i * 4 + 4].try_into().unwrap());
                let (cmd, a, b, n, magic) = (w(0), w(1), w(2), w(3) as usize, w(5));
                self.head.clear();
                // somebody who does not speak this language has no business here
                if magic != !cmd || n > 1 << 20 || !self.up && cmd != CNXN || self.up && n > MAX { self.dead = true; return; }
                self.cmd = (cmd, a, b);
                self.left = n;
                self.body = vec![];
                if n > 0 { continue; }
            } else {
                let k = d.len().min(self.left);
                self.left -= k;
                if self.cmd.0 == WRTE { if let Some(s) = self.streams.iter().find(|s| s.id == self.cmd.2) { s.rx.q.borrow_mut().extend(&d[..k]); } } else { self.body.extend_from_slice(&d[..k]); }
                d = &d[k..];
                if self.left > 0 { return; }
            }
            self.message(m);
        }
    }
    fn message(&mut self, m: &mut Machine) {
        let (cmd, a, b) = self.cmd;
        let body = std::mem::take(&mut self.body);
        match cmd {
            CNXN => {
                self.streams.clear();
                self.up = true;
                self.ver = a.min(VERSION);
                self.max = (b as usize).clamp(4096, 256 << 10);
                let p = |k: &str| m.vm.props.iter().find(|x| x.0 == k).map_or("", |x| &x.1).to_string();
                let s = format!("device::ro.product.name={};ro.product.model={};ro.product.device={};features={FEATURES}", p("ro.product.name"), p("ro.product.model"), p("ro.product.device"));
                self.send(CNXN, VERSION, MAX as u32, s.as_bytes());
            }
            OPEN if self.cx.leaving() => self.later.push((a, body)),
            OPEN => {
                let name = String::from_utf8_lossy(&body).trim_end_matches('\0').to_string();
                let (rx, tx): (Rc<Pipe>, Rc<Pipe>) = Default::default();
                self.cx.0.m.set(m);
                if let Some(v) = name.strip_prefix("reverse:") { let r = self.reverse(m, v); self.serve(a, just(&self.cx.clone(), tx.clone(), r), rx, tx, false); return; }
                match service(&self.cx, &name, rx.clone(), tx.clone()) {
                    Some(j) => { self.serve(a, Some(j), rx, tx, name.starts_with("shell,v2")); if ["tcp:", "local"].iter().any(|k| name.starts_with(k)) { self.streams.last_mut().unwrap().door = true; } }
                    None => self.send(CLSE, 0, a, &[]),
                }
            }
            OKAY => if let Some(s) = self.streams.iter_mut().find(|s| s.id == b) { s.busy = false; if s.peer == 0 { s.peer = a; } },
            WRTE => match self.streams.iter_mut().find(|s| s.id == b && !s.over) { Some(s) => { s.owe = true; s.rx.asked.set(s.rx.asked.get().map(|_| true)); } None => self.send(CLSE, 0, a, &[]) },
            CLSE => if let Some(i) = self.streams.iter().position(|s| s.id == b && !s.over) { let s = &mut self.streams[i]; s.rx.shut.set(true); s.tx.gone.set(true); s.over = true; if !s.door { self.streams.remove(i); } self.send(CLSE, b, a, &[]); },
            _ => {}
        }
    }
    fn serve(&mut self, peer: u32, job: Option<Job>, rx: Rc<Pipe>, tx: Rc<Pipe>, v2: bool) { self.last += 1; self.streams.push(Stream { id: self.last, peer, rx, owe: false, tx, busy: false, job, v2, follow: None, door: false, over: false }); self.send(OKAY, self.last, peer, &[]); }
    /// `adb reverse` in all its forms. The answer, as adbd gives it
    fn reverse(&mut self, m: &mut Machine, v: &str) -> String {
        let no = |s: String| format!("FAIL{:04x}{s}", s.len());
        if v == "list-forward" { let l: String = self.rev.iter().map(|r| format!("(reverse) {} {}\n", r.at, r.to)).collect(); return format!("{:04x}{l}", l.len()); }
        if v == "killforward-all" { self.unlisten(m); return "OKAY".into(); }
        if let Some(at) = v.strip_prefix("killforward:") { let Some(i) = self.rev.iter().position(|r| r.at == at) else { return no(format!("listener '{at}' not found")) }; let r = self.rev.remove(i); let _ = m.vm.ext.files.close(r.fd); return "OKAY".into(); }
        let Some(v) = v.strip_prefix("forward:") else { return no(format!("unknown command: {v}")) };
        let (v, keep) = v.strip_prefix("norebind:").map_or((v, false), |v| (v, true));
        let Some((at, to)) = v.split_once(';') else { return no("bad forward".into()) };
        if let Some(r) = self.rev.iter_mut().find(|r| r.at == at) { if keep { return no("cannot rebind existing socket".into()); } r.to = to.into(); return "OKAY".into(); }
        match listen(m, at) {
            Ok((fd, port)) => { let free = at == "tcp:0"; self.rev.push(Rev { at: if free { format!("tcp:{port}") } else { at.into() }, to: to.into(), fd }); if free { let p = port.to_string(); format!("OKAY{:04x}{p}", p.len()) } else { "OKAY".into() } }
            Err(e) => no(format!("cannot bind listener: {}", strerror(e))),
        }
    }
    fn unlisten(&mut self, m: &mut Machine) { for r in self.rev.drain(..) { let _ = m.vm.ext.files.close(r.fd); } }
    /// In the process of the next app: before that begins, everything is there that it may connect to.
    pub fn listen(&mut self, m: &mut Machine) { self.rev.retain_mut(|r| listen(m, &r.at).map(|x| r.fd = x.0).is_ok()); }
    /// Somebody in the device has connected to one of these: the other side is asked for its end.
    fn knock(&mut self, m: &mut Machine) {
        if self.cx.leaving() { return; }
        for i in 0..self.rev.len() {
            while let Ok(Some(fd)) = m.vm.ext.files.unix_accept(self.rev[i].fd, 0) {
                let (rx, tx): (Rc<Pipe>, Rc<Pipe>) = Default::default();
                let j = carry(self.cx.clone(), File { cx: self.cx.clone(), fd }, rx.clone(), tx.clone());
                self.last += 1;
                // (nothing is sent before it has said that it is there)
                self.streams.push(Stream { id: self.last, peer: 0, rx, owe: false, tx, busy: true, job: Some(Box::pin(j)), v2: false, follow: None, door: true, over: false });
                let to = format!("{}\0", self.rev[i].to);
                self.send(OPEN, self.last, 0, to.as_bytes());
                self.cx.moved();
            }
        }
    }
    /// The connection has ended. What it had open is closed.
    pub fn end(&mut self, m: &mut Machine) { self.unlisten(m); self.streams.clear(); for fd in self.cx.0.shut.take() { let _ = m.vm.ext.files.close(fd); } crate::natives::io::wake_io(&mut m.vm); }
    /// Look after everything that is going on. Returns when to come back, in ns from now, and whether something has moved.
    pub fn run(&mut self, m: &mut Machine) -> (u64, bool) {
        let cx = self.cx.clone();
        cx.0.m.set(m);
        // what lies in the shared storage from now on comes from the shell
        m.vm.ext.files.watch.shell.set(true);
        if !cx.leaving() { for (a, b) in std::mem::take(&mut self.later) { (self.cmd, self.body) = ((OPEN, a, 0), b); self.message(m); } }
        let mut any = false;
        let mut w = Context::from_waker(Waker::noop());
        for _ in 0..16 {
            cx.0.moved.set(false);
            cx.0.wake.set(u64::MAX);
            self.knock(m);
            let mut i = 0;
            while i < self.streams.len() {
                let s = &mut self.streams[i];
                if let Some(j) = &mut s.job { if j.as_mut().poll(&mut w).is_ready() { s.job = None; s.tx.shut.set(true); s.tx.gone.set(true); s.rx.gone.set(true); s.rx.q.borrow_mut().clear(); cx.moved(); } }
                if let Some(w) = cx.0.follow.take() { s.follow = Some(w); }
                let (id, peer) = (s.id, s.peer);
                if s.over { if s.job.is_none() { self.streams.remove(i); } else { i += 1; } continue; }
                let ok = s.owe && s.rx.q.borrow().len() < 4096;
                if ok { s.owe = false; }
                let n = if s.busy { 0 } else { s.tx.q.borrow().len().min(self.max) };
                let d: Vec<u8> = if n > 0 { s.busy = true; s.rx.asked.set(s.rx.asked.get().map(|_| false)); s.tx.q.borrow_mut().drain(..n).collect() } else { vec![] };
                let end = !s.busy && s.tx.shut.get() && s.job.is_none();
                if ok { self.send(OKAY, id, peer, &[]); cx.moved(); }
                if n > 0 { self.send(WRTE, id, peer, &d); cx.moved(); }
                if end { self.streams.remove(i); self.send(CLSE, id, peer, &[]); cx.moved(); } else { i += 1; }
            }
            for fd in cx.0.shut.take() { let _ = m.vm.ext.files.close(fd); }
            if !cx.0.moved.get() { break; }
            any = true;
            if !self.hungry() { break; }
        }
        m.vm.ext.files.watch.shell.set(false);
        let at = cx.0.wake.get();
        (if cx.0.moved.get() { 0 } else if at == u64::MAX { at } else { at.saturating_sub(m.vm.host.now()) }, any)
    }
    /// Does somebody wait for the answer of an app, or of a helper beside it?
    pub fn asked(&self) -> bool { self.streams.iter().any(|s| s.job.is_some() && s.rx.asked.get() == Some(true)) }
    /// Does a command wait for Java?
    pub fn asks(&self) -> bool { self.cx.asks() }
    /// This process is about to be replaced: whoever waits for nothing in particular is to come to an end.
    pub fn leave(&mut self) { self.cx.0.leaving.set(true); }
    pub fn idle(&self) -> bool { self.streams.iter().all(|s| s.follow.is_some() && !s.busy && s.tx.q.borrow().is_empty()) && self.out.is_empty() }
    /// Cut off what is left. A stream goes on only if everything it had to say is out: with a gap in it nobody could read the rest.
    pub fn cut(&mut self) { for s in std::mem::take(&mut self.streams) { if s.follow.is_some() && s.tx.q.borrow().is_empty() { self.streams.push(s); continue; } let q = std::mem::take(&mut *s.tx.q.borrow_mut()); if !s.busy && !q.is_empty() { let v: Vec<u8> = q.into_iter().collect(); self.send(WRTE, s.id, s.peer, &v[..v.len().min(self.max)]); } self.send(CLSE, s.id, s.peer, &[]); } }
}
impl Default for Conn { fn default() -> Conn { Conn::new() } }

/// A shell for whoever sits at this computer: the console of the program. One session, without a protocol.
pub struct Console { cx: Cx, rx: Rc<Pipe>, tx: Rc<Pipe>, job: Option<Job> }
impl Console {
    pub fn new() -> Console { Console { cx: Conn::new().cx, rx: Default::default(), tx: Default::default(), job: None } }
    /// Keys
    pub fn feed(&mut self, d: &[u8]) { self.rx.q.borrow_mut().extend(d); }
    /// Returns when to come back, in ns from now, what there is to print, and whether somebody has typed `exit`.
    pub fn run(&mut self, m: &mut Machine) -> (u64, Vec<u8>, bool) {
        self.cx.0.m.set(m);
        m.vm.ext.files.watch.shell.set(true);
        let r = self.run_(m);
        m.vm.ext.files.watch.shell.set(false);
        r
    }
    fn run_(&mut self, m: &mut Machine) -> (u64, Vec<u8>, bool) {
        let mut w = Context::from_waker(Waker::noop());
        let (mut out, mut any) = (vec![], false);
        for _ in 0..16 {
            self.cx.0.moved.set(false);
            self.cx.0.wake.set(u64::MAX);
            if self.job.is_none() { let c = self.cx.clone(); let (rx, tx) = (self.rx.clone(), self.tx.clone()); self.job = Some(Box::pin(async move { sh::session(c, &["TERM=xterm".into()], "", rx, tx).await })); }
            if let Some(j) = &mut self.job { if j.as_mut().poll(&mut w).is_ready() { self.job = None; out.extend(self.tx.q.borrow_mut().drain(..)); return (u64::MAX, out, true); } }
            out.extend(self.tx.q.borrow_mut().drain(..));
            for fd in self.cx.0.shut.take() { let _ = m.vm.ext.files.close(fd); }
            any |= self.cx.0.moved.get();
            if !self.cx.0.moved.get() || out.len() > 64 << 10 { break; }
        }
        let at = self.cx.0.wake.get();
        (if any { 0 } else if at == u64::MAX { at } else { at.saturating_sub(m.vm.host.now()) }, out, false)
    }
}
impl Default for Console { fn default() -> Console { Console::new() } }

/// Bytes that were written as digits, for the next process
fn unhex(d: &str) -> Option<Vec<u8>> { (0..d.len() / 2).map(|i| u8::from_str_radix(d.get(i * 2..i * 2 + 2)?, 16).ok()).collect() }
fn word(d: &[u8]) -> u32 { u32::from_le_bytes(d[..4].try_into().unwrap()) }
/// Text and nothing else.
fn just(cx: &Cx, tx: Rc<Pipe>, s: impl Into<Vec<u8>>) -> Option<Job> { let (cx, s) = (cx.clone(), s.into()); Some(Box::pin(async move { tx.write(&cx, &s).await; })) }
fn service(cx: &Cx, name: &str, rx: Rc<Pipe>, tx: Rc<Pipe>) -> Option<Job> {
    let (k, v) = name.split_once(':').unwrap_or((name, ""));
    let mut o = k.split(',');
    let c = cx.clone();
    match o.next()? {
        "shell" => {
            let o: Vec<String> = o.map(|x| x.to_string()).collect();
            let v = v.to_string();
            Some(Box::pin(async move { sh::session(c, &o, &v, rx, tx).await }))
        }
        "exec" => { let v = v.to_string(); Some(Box::pin(async move { sh::session(c, &["raw".into()], &v, rx, tx).await })) }
        // the words of `cmd` as they are, without a shell
        "abb_exec" => { let w = std::iter::once("cmd").chain(v.split('\0')).map(String::from).collect(); Some(Box::pin(async move { let o = sh::Io::Pipe(tx); cmds::run(&mut sh::Sh::new(c), w, sh::Fds { i: sh::Io::Pipe(rx), o: o.clone(), e: o }).await; })) }
        "sync" => Some(Box::pin(async move { sync::serve(c, rx, tx).await })),
        "reboot" => { cx.vm().ext.fw.cmds.push("home".into()); just(cx, tx, "") }
        "root" => just(cx, tx, "adbd cannot run as root in production builds\n"),
        "unroot" => just(cx, tx, "adbd not running as root\n"),
        "remount" => just(cx, tx, "the system image of Tinydroid is read-only\n"),
        "disable-verity" | "enable-verity" => just(cx, tx, "there is no verity in Tinydroid\n"),
        "tcpip" | "usb" => just(cx, tx, "Tinydroid listens on this computer only\n"),
        "jdwp" if v.is_empty() => just(cx, tx, format!("{NO_JDWP}\n")),
        "jdwp" => { cx.vm().log(5, "adbd", NO_JDWP); None }
        // a list that is empty and stays so
        "track-jdwp" | "track-app" => Some(Box::pin(async move { tx.write(&c, b"0000").await; loop { if rx.read(&c, 4096).await.is_empty() || c.leaving() { break; } } })),
        "localabstract" => scrcpy::call(cx, v, &rx, &tx).or_else(|| door(cx, &[&[0], v.as_bytes()].concat(), rx, tx)),
        "localfilesystem" => door(cx, v.as_bytes(), rx, tx),
        "tcp" => door(cx, name.as_bytes(), rx, tx),
        "framebuffer" => Some(Box::pin(async move { droid::framebuffer(c, tx).await })),
        _ => None,
    }
}
/// A local socket of an app.
fn door(cx: &Cx, name: &[u8], rx: Rc<Pipe>, tx: Rc<Pipe>) -> Option<Job> {
    rx.asked.set(Some(false));
    if let Some(p) = name.strip_prefix(b"tcp:") {
        let (c, p) = (cx.clone(), std::str::from_utf8(p).ok()?.parse().ok()?);
        if let Some(s) = dial(cx, p) { return Some(Box::pin(carry(c, s, rx, tx))); }
        let end = cx.vm().ext.adb.as_ref()?.called.iter().find(|x| x.0 == p)?.1;
        if cx.vm().host.now() >= end { return None; }
        return Some(Box::pin(async move { while c.vm().host.now() < end && !c.leaving() { if let Some(s) = dial(&c, p) { return carry(c, s, rx, tx).await; } c.sleep(10_000_000).await; } }));
    }
    let f = &mut cx.vm().ext.files;
    let s = File { cx: cx.clone(), fd: f.unix(2) };
    f.unix_call(s.fd, name, true).ok()?;
    crate::natives::io::wake_io(cx.vm());
    Some(Box::pin(carry(cx.clone(), s, rx, tx)))
}
/// A server of the app, or of a helper beside it (adb forward tcp:N tcp:M)
fn dial(cx: &Cx, port: u16) -> Option<File> {
    let vm = cx.vm();
    let kind = vm.ext.files.dial(&(SELF, 1), &(SELF, port))?;
    let fd = vm.ext.files.add(crate::vfs::OpenFile { kind, pos: 0, flags: 2, path: String::new() });
    crate::natives::io::wake_io(vm);
    if let Some(s) = &mut vm.ext.adb { if !s.called.iter().any(|x| x.0 == port) { s.called.push((port, 0)); } }
    Some(File { cx: cx.clone(), fd })
}
/// /proc/net/unix as the shell sees it: who listens at a local socket. Tools look there for the one of an app, or of a program that they have just started.
pub fn sockets(vm: &Vm) -> String {
    let apps = vm.ext.files.doors().into_iter().map(|d| d.0).filter(|n| !n.starts_with("tcp "));
    let ours = vm.ext.adb.iter().flat_map(|s| &s.casts).filter_map(|c| c.upgrade()).filter_map(|c| c.waits().map(|n| format!("\0{n}")));
    let lines = apps.chain(ours).enumerate().map(|(i, n)| format!("0000000000000000: 00000002 00000000 00010000 0001 01 {:5} {}\n", 20000 + i, n.replace('\0', "@")));
    std::iter::once("Num       RefCount Protocol Flags    Type St Inode Path\n".to_string()).chain(lines).collect()
}
/// Listen in the device for `adb reverse`: the descriptor, and the port
fn listen(m: &mut Machine, at: &str) -> Result<(i32, u16), i32> {
    let f = &mut m.vm.ext.files;
    if let Some(p) = at.strip_prefix("tcp:") { return f.tcp_serve((SELF, p.parse().map_err(|_| 22)?)); }
    let name = if let Some(n) = at.strip_prefix("localabstract:") { [&[0], n.as_bytes()].concat() } else { at.strip_prefix("localfilesystem:").ok_or(22)?.into() };
    let fd = f.unix(2);
    if let Err(e) = f.unix_bind(fd, &name) { let _ = f.close(fd); return Err(e); }
    Ok((fd, 0))
}
/// Both directions between a socket of the device and adb, until one side has had enough. What has come for the device is there before it ends.
async fn carry(c: Cx, s: File, rx: Rc<Pipe>, tx: Rc<Pipe>) {
    let fd = s.fd;
    let mut b = vec![0u8; 16 << 10];
    enum Got { In(usize), Out, End }
    // whoever had the last turn comes second
    let mut turn = false;
    loop {
        let g = c.until(|| {
            if c.leaving() { return Some(Got::End); }
            turn = !turn;
            for k in [turn, !turn] {
                if k { if !rx.q.borrow().is_empty() && c.vm().ext.files.room(fd) { return Some(Got::Out); } }
                else if !tx.gone.get() && tx.q.borrow().len() < ROOM { match c.vm().ext.files.read(fd, &mut b, None, &mut |_| {}) { Ok(Some(0)) | Err(_) => return Some(Got::End), Ok(Some(n)) => return Some(Got::In(n)), Ok(None) => {} } }
            }
            if rx.shut.get() && rx.q.borrow().is_empty() { Some(Got::End) } else { None }
        }).await;
        match g { Got::End => break, Got::In(n) => { tx.write(&c, &b[..n]).await; } Got::Out => { let d = rx.read(&c, 16 << 10).await; if c.vm().ext.files.write_whole(fd, &d).is_err() { break; } } }
    }
}
/// What went wrong with a file, in the words of the C library
pub fn strerror(e: i32) -> &'static str { crate::natives::io::words(e).unwrap_or("I/O error") }
#[cfg(test)]
mod tests {
    use super::*;
    /// What one process says of a connection is what the next one says of it, too.
    #[test]
    fn from_one_process_to_the_next() {
        let mut c = Conn::new();
        (c.up, c.last, c.max) = (true, 9, 70000);
        let s = |id: u32, follow: Option<Vec<String>>| Stream { id, peer: id + 100, rx: Default::default(), owe: false, tx: Default::default(), busy: false, job: None, v2: id == 3, follow, door: false, over: false };
        // `am instrument`, a command that goes on, and one that ends with this process
        c.streams = vec![s(3, Some(vec![])), s(4, Some(vec!["monkey".into(), "a_b/c:d+".into(), "\u{e9} ".into()])), s(5, None)];
        c.streams[1].busy = true;
        c.rev = vec![Rev { at: "tcp:8081".into(), to: "tcp:19000".into(), fd: 7 }, Rev { at: "localabstract:a b".into(), to: "tcp:1".into(), fd: 8 }];
        c.later = vec![(77, b"shell:echo ,_:+\0".to_vec())];
        c.head = b"WRTE".to_vec();
        let t = c.state().unwrap();
        // (a comma stands between two connections, and the first colon behind the number of the socket)
        assert!(!t.contains(','));
        let d = Conn::resume(&t).unwrap();
        assert_eq!((d.ver, d.max, d.last, d.up, &d.head), (c.ver, 70000, 9, true, &c.head));
        assert_eq!(d.streams.iter().map(|s| (s.id, s.peer, s.v2, s.busy)).collect::<Vec<_>>(), [(3, 103, true, false), (4, 104, false, true)]);
        assert_eq!((d.rev.iter().map(|r| format!("{}>{}", r.at, r.to)).collect::<Vec<_>>(), &d.later), (vec!["tcp:8081>tcp:19000".to_string(), "localabstract:a b>tcp:1".into()], &c.later));
        for t in ["", "1", "1/2/3_", "1/2/3_x:zz", "1/2/3_1/2/3:0g", "1/2/3_r:41"] { assert!(Conn::resume(t).is_none(), "{t}"); }
    }
    /// What has come for a stream that goes on, and nobody has read yet, is there afterwards, and the other side still hears that it has come.
    #[test]
    fn nothing_is_lost_on_the_way() {
        let mut c = Conn::new();
        (c.up, c.last) = (true, 2);
        let s = |id: u32, owe: bool, rx: &[u8]| { let p = Pipe::default(); p.q.borrow_mut().extend(rx); Stream { id, peer: id + 100, rx: Rc::new(p), owe, tx: Default::default(), busy: id == 2, job: None, v2: false, follow: Some(vec!["logcat".into(), "a:b".into()]), door: false, over: false } };
        c.streams = vec![s(1, true, &[2, 0, 255, b':', b'_']), s(2, false, &[])];
        let t = c.state().unwrap();
        assert!(!t.contains(','));
        let d = Conn::resume(&t).unwrap();
        assert_eq!(d.streams.iter().map(|s| (s.id, s.owe, s.busy, s.rx.q.borrow().iter().copied().collect::<Vec<u8>>())).collect::<Vec<_>>(), [(1, true, false, vec![2, 0, 255, b':', b'_']), (2, false, true, vec![])]);
        // too much for that: the connection ends, and whoever has sent it knows it
        c.streams = vec![s(1, true, &[7; 5000])];
        assert!(c.state().is_none());
    }
}
