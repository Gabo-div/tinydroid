//! The server of scrcpy, for tools that show the screen of a phone on a computer and touch it there. They
//! bring it along as a program for Android, and nobody looks into that file here: what it would say and hear is done by this one, in version 4 of its protocol, with H.264
//! and without sound. Its streams go on when another app takes the place of this process.
use super::sh::{Fds, Sh};
use super::*;
use crate::fw::lab::{Film, Wish};
use crate::gfx::geom::IRect;

const SERVER: &str = "com.genymobile.scrcpy.Server";
/// Whoever has a version that begins with another number means something else by the same bytes.
const VERSION: &str = "4.0";
/// What a packet of the film is, beside its time: what a decoder has to know, a picture that needs none before it
const CONFIG: u64 = 1 << 62;
const KEY: u64 = 1 << 61;
/// At least so long from one picture to the next (ns): more than 60 in a second the screen does not have either
const PACE: u64 = 1_000_000_000 / 60;
/// About so many bytes for a picture, and half as many if there are twice as many of them
const ROOM: usize = 48 << 10;
fn room(pace: u64) -> usize { (ROOM as u64 * pace.min(2 * PACE) / (2 * PACE)) as usize }
/// Nothing happens on the screen: after so long the same picture comes again, or whoever watches takes the film for broken
const STILL: u64 = 2_000_000_000;
/// The longest message that is read. The pipe asks for nothing more while it has as much as that.
const MOST: usize = 4096;
/// The sockets that a server may wait for
const VIDEO: u8 = 1;
const CONTROL: u8 = 2;

/// One server. All of its streams have it. `due`: sockets that are still to come; `size`: of the picture that whoever touches it has seen; `fresh`: he wants one that needs
/// none before it; `over`: one of the sockets is closed, and all of it ends with that
pub struct Cast { name: String, words: Vec<String>, o: Opts, due: Cell<u8>, size: Cell<(i32, i32)>, fresh: Cell<bool>, over: Cell<bool> }
impl Cast { /** The socket where it waits for somebody */ pub fn waits(&self) -> Option<&str> { (self.due.get() != 0).then_some(&self.name) } }
struct End(Rc<Cast>);
impl Drop for End { fn drop(&mut self) { self.0.over.set(true); } }

/// What it is asked for. `max`: no side of the picture is longer; `pace`: from one picture to the next, in ns; which sockets there are; what is said besides the pictures.
/// `tidy`: the file that it came as goes; `due`: it began in the process before this one, and so many sockets were still to come
#[derive(Debug)]
struct Opts { max: i32, pace: u64, video: bool, control: bool, dummy: bool, device: bool, stream: bool, frame: bool, tidy: bool, due: Option<u8> }
/// The name of its socket, and the rest
fn parse(w: &[String]) -> Result<(String, Opts), String> {
    let v = w.first().ok_or("Missing client version")?;
    if v.split('.').next() != VERSION.split('.').next() { return Err(format!("The server version ({VERSION}) does not match the client ({v})")); }
    let mut o = Opts { max: 0, pace: PACE, video: true, control: true, dummy: true, device: true, stream: true, frame: true, tidy: true, due: None };
    let (mut name, mut sound, mut forward) = ("scrcpy".to_string(), true, false);
    for x in &w[1..] {
        let no = || format!("Tinydroid cannot do this: {x}");
        let (k, v) = x.split_once('=').ok_or_else(no)?;
        let on = v == "true";
        match k {
            "scid" => name = format!("scrcpy_{:08x}", u32::from_str_radix(v, 16).map_err(|_| no())?),
            "max_size" => o.max = v.parse::<u16>().map_err(|_| no())? as i32,
            "max_fps" => { let n: f64 = v.parse().map_err(|_| no())?; if n > 0. { o.pace = PACE.max((1e9 / n) as u64); } }
            "audio" => sound = on,
            "tunnel_forward" => forward = on,
            "video" => o.video = on,
            "control" => o.control = on,
            "send_dummy_byte" => o.dummy = on,
            "send_device_meta" => o.device = on,
            "send_stream_meta" => o.stream = on,
            "send_frame_meta" => o.frame = on,
            "cleanup" => o.tidy = on,
            "raw_stream" => if on { (o.dummy, o.device, o.stream, o.frame) = (false, false, false, false); },
            "due" => o.due = Some(v.parse().map_err(|_| no())?),
            // how good a picture is goes by what there is to see, and this device never sleeps
            "log_level" | "video_bit_rate" | "video_codec_options" | "video_encoder" | "clipboard_autosync" | "power_on" | "stay_awake" | "downsize_on_error" => {}
            "video_codec" if v == "h264" => {}
            "display_id" if v == "0" => {}
            _ => return Err(no()),
        }
    }
    if sound { return Err("Tinydroid has no sound for this: it takes audio=false".into()); }
    if !forward { return Err("Tinydroid does not call anybody: it takes tunnel_forward=true (scrcpy --force-adb-forward)".into()); }
    Ok((name, o))
}
/// The size of the film, as the server that is meant here makes it
fn fit(w: i32, h: i32, max: i32) -> (i32, i32) {
    let (mut long, mut short) = (w.max(h), w.min(h));
    if max > 0 && long > max { (long, short) = (max, max * short / long); }
    if (long | short) & 7 != 0 { long &= !7; short = (short + 4 & !7).min(long); }
    let (long, short) = (long.max(16), short.max(16));
    if h > w { (short, long) } else { (long, short) }
}
/// How long the message is that begins here, as soon as that can be said. 0: nobody knows it, or nobody would wait for the end of it
fn long(b: &[u8]) -> Option<usize> {
    let n = |r: std::ops::Range<usize>| Some(b.get(r)?.iter().fold(0usize, |a, x| a << 8 | *x as usize));
    let k = *b.first()?;
    let all = match k { 0 => 14, 1 => 5 + n(1..5)?, 2 => 32, 3 => 21, 4 | 8 | 10 => 2, 5 | 6 | 7 | 11 | 15 | 17 => 1, 9 => 14usize.saturating_add(n(10..14)?), 14 => 3, 16 => 2 + n(1..2)?, _ => 0 };
    // type 9 (SET_CLIPBOARD) is skipped as it arrives, so it may exceed MOST
    Some(if k != 9 && all > MOST { 0 } else { all })
}

fn casts(cx: &Cx) -> &mut Vec<Weak<Cast>> { &mut cx.vm().ext.adb.get_or_insert_with(Default::default).casts }
fn find(cx: &Cx, name: &str) -> Option<Rc<Cast>> { casts(cx).iter().filter_map(|c| c.upgrade()).find(|c| c.name == name && !c.over.get()) }
fn make(cx: &Cx, name: String, words: &[String], o: Opts) -> Rc<Cast> {
    let c = Rc::new(Cast { name, words: words.iter().filter(|x| !x.starts_with("due=")).cloned().collect(), o, due: Cell::new(0), size: Default::default(), fresh: Default::default(), over: Default::default() });
    let l = casts(cx);
    l.retain(|c| c.strong_count() > 0);
    l.push(Rc::downgrade(&c));
    c
}
/// `app_process`: Android starts programs in Java with it, and for this shell there is one.
pub async fn server(sh: &Sh, a: &[String], fd: &Fds) -> i32 {
    let cx = &sh.cx;
    let no = async |s: String| { fd.e.write(cx, format!("{s}\n").as_bytes()).await; 1 };
    // (options of the virtual machine, a folder, the class, and what that is told)
    let mut w = a[1..].iter().skip_while(|x| x.starts_with('-')).skip(1);
    let class = w.next().map_or("", |x| x);
    if class != SERVER { return no(format!("app_process: Tinydroid has only the server of scrcpy for it, not '{class}'")).await; }
    let words: Vec<String> = w.cloned().collect();
    let (name, o) = match parse(&words) { Ok(x) => x, Err(e) => return no(format!("ERROR: {e}")).await };
    let (due, there) = (o.due, find(cx, &name));
    if due.is_none() && there.is_some() { return no(format!("ERROR: Address already in use: {name}")).await; }
    // (whoever has brought it may be gone before this ends, and would leave one behind each time)
    if let (true, None, Some(p)) = (o.tidy, due, sh.vars.get("CLASSPATH")) { let _ = cx.vm().ext.files.fs.remove(&sh.path(p.split(':').next().unwrap()), Some(false)); }
    let c = there.unwrap_or_else(|| make(cx, name, &words, o));
    c.due.set(due.unwrap_or(if c.o.video { VIDEO } else { 0 } | if c.o.control { CONTROL } else { 0 }));
    // its streams in the process before this one are there again when everybody has had a turn
    if due.is_some() { cx.sleep(1_000_000_000).await; }
    cx.until(|| if cx.leaving() || c.over.get() || c.due.get() == 0 && Rc::strong_count(&c) == 1 { Some(()) } else { None }).await;
    if c.over.get() || !cx.leaving() { return 0; }
    cx.follow(a.iter().filter(|x| !x.starts_with("due=")).cloned().chain([format!("due={}", c.due.get())]).collect()).await
}
/// Somebody calls at this socket of the device. If a server waits there he gets what is next.
pub fn call(cx: &Cx, name: &str, rx: &Rc<Pipe>, tx: &Rc<Pipe>) -> Option<Job> {
    let c = find(cx, name)?;
    let (cx, rx, tx, due) = (cx.clone(), rx.clone(), tx.clone(), c.due.get());
    if due & VIDEO != 0 { c.due.set(due & !VIDEO); return Some(Box::pin(video(cx, c, None, rx, tx))); }
    if due & CONTROL != 0 { c.due.set(due & !CONTROL); return Some(Box::pin(control(cx, c, false, rx, tx))); }
    None
}
/// A stream that began in the process before this one (`words`): the film, its size and when it began, or the fingers; and then what the server was asked for
pub async fn resume(cx: Cx, w: &[String], rx: Rc<Pipe>, tx: Rc<Pipe>) {
    let n = |i: usize| w.get(i).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let words = w.get(4..).unwrap_or(&[]);
    let Ok((name, o)) = parse(words) else { return };
    let c = find(&cx, &name).unwrap_or_else(|| make(&cx, name, words, o));
    if w[0] == "video" { video(cx, c, Some(((n(1) as i32, n(2) as i32), n(3))), rx, tx).await } else { control(cx, c, true, rx, tx).await }
}
/// The first word of a stream that goes on
pub const GOES_ON: &str = "scrcpy";
async fn next_process(cx: &Cx, c: &Cast, what: &str, n: [i64; 3]) { cx.follow([GOES_ON.to_string(), what.into()].into_iter().chain(n.map(|n| n.to_string())).chain(c.words.iter().cloned()).collect()).await; }

/// What the first socket says of the device
fn hello(cx: &Cx, o: &Opts) -> Vec<u8> {
    let mut b = if o.dummy { vec![0] } else { vec![] };
    if o.device {
        let n = cx.vm().props.iter().find(|p| p.0 == "ro.product.model").map_or("", |p| &p.1);
        let k = (0..=n.len().min(63)).rev().find(|k| n.is_char_boundary(*k)).unwrap_or(0);
        b.extend(&n.as_bytes()[..k]);
        b.resize(b.len() + 64 - k, 0);
    }
    b
}
/// The film, until somebody has had enough of it. `on`: it began in the process before this one, with a picture of that size, and then.
async fn video(cx: Cx, c: Rc<Cast>, on: Option<((i32, i32), i64)>, rx: Rc<Pipe>, tx: Rc<Pipe>) {
    let _end = End(c.clone());
    let o = &c.o;
    let sized = |(w, h): (i32, i32)| [1 << 31, w as u32, h as u32].into_iter().flat_map(u32::to_be_bytes);
    let packet = |b: &mut Vec<u8>, what: u64, d: &[u8]| { if o.frame { b.extend(what.to_be_bytes()); b.extend((d.len() as u32).to_be_bytes()); } b.extend(d); };
    let wants = || { let s = &cx.vm().ext.fw.screen; fit(s.w, s.h, o.max) };
    let (mut size, start) = on.unwrap_or_else(|| (wants(), cx.vm().host.wall_ms()));
    if on.is_none() { let mut b = hello(&cx, o); if o.stream { b.extend(b"h264"); b.extend(sized(size)); } tx.write(&cx, &b).await; }
    let mut film: Option<Rc<RefCell<Film>>> = None;
    // the time of the last picture (us)
    let mut time = 0;
    let pack = |s: crate::fw::lab::Shot, f: &Film, size: &mut (i32, i32), time: &mut u64| -> Vec<u8> {
        let mut b = vec![];
        if f.wish.size != *size { *size = f.wish.size; if o.stream { b.extend(sized(*size)); } }
        c.size.set(*size);
        let ago = cx.vm().host.now().saturating_sub(s.at) / 1000;
        *time = (*time + 1).max(((cx.vm().host.wall_ms() - start).max(0) as u64 * 1000).saturating_sub(ago));
        if s.key { packet(&mut b, CONFIG, &f.head); }
        packet(&mut b, if s.key { KEY | *time } else { *time }, &s.d);
        b
    };
    loop {
        let mut turned = None;
        let go = cx.until(|| {
            if cx.leaving() || c.over.get() || tx.gone.get() || rx.shut.get() { return Some(None); }
            let vm = cx.vm();
            // it begins, or the device was turned
            if film.as_ref().is_none_or(|f| !f.borrow().fits(vm)) {
                if let Some(old) = film.take() {
                    let shots = old.borrow_mut().finish();
                    if !shots.is_empty() { turned = Some((old, shots)); }
                }
                let (w, h) = wants();
                film = Some(Film::new(vm, Wish { size: (w, h), at: IRect::new(0, 0, w, h), room: room(o.pace), pace: o.pace, keys: u64::MAX }));
                if turned.is_some() { return Some(None); }
            }
            let mut f = film.as_ref()?.borrow_mut();
            // (nobody makes pictures for somebody who has not taken the last one yet)
            f.open = tx.q.borrow().is_empty();
            if !f.open { return None; }
            match f.next(vm, c.fresh.replace(false), STILL) { Ok(s) => Some(Some(s)), Err(at) => { cx.again(at); None } }
        }).await;
        if let Some((old, shots)) = turned {
            let mut ok = true;
            for s in shots { let b = pack(s, &old.borrow(), &mut size, &mut time); if !tx.write(&cx, &b).await { ok = false; break; } }
            if !ok { break; }
            continue;
        }
        let (Some(s), Some(f)) = (go, &film) else { break };
        let b = pack(s, &f.borrow(), &mut size, &mut time);
        if !tx.write(&cx, &b).await { break; }
    }
    if cx.leaving() && !c.over.get() && !tx.gone.get() {
        if let Some(f) = &film {
            let shots = f.borrow_mut().finish();
            for s in shots { let b = pack(s, &f.borrow(), &mut size, &mut time); tx.q.borrow_mut().extend(b); }
        }
        next_process(&cx, &c, "video", [size.0 as i64, size.1 as i64, start]).await;
    }
}
/// Fingers and keys. They go through `robot()`, as `input` does.
async fn control(cx: Cx, c: Rc<Cast>, on: bool, rx: Rc<Pipe>, tx: Rc<Pipe>) {
    let _end = End(c.clone());
    if !on && !c.o.video { tx.write(&cx, &hello(&cx, &c.o)).await; }
    let over = || cx.leaving() || c.over.get();
    // the process of an app that has just been opened does not know yet which one it is
    while cx.vm().ext.fw.pkg.is_empty() && !over() && !rx.shut.get() { cx.sleep(10_000_000).await; }
    // the finger that is on the screen and where, bytes left to skip of a clipboard message, and whether we already logged that clipboard text is ignored
    let (mut finger, mut skip, mut clip): (Option<(u64, f32, f32)>, usize, bool) = (None, 0, false);
    loop {
        let b: Vec<u8> = cx.until(|| {
            let mut q = rx.q.borrow_mut();
            if skip > 0 { let k = q.len().min(skip); q.drain(..k); skip -= k; if skip > 0 { return if over() || rx.shut.get() { Some(vec![]) } else { None }; } }
            loop {
                match long(q.make_contiguous()) {
                    Some(0) => { cx.vm().log(6, "scrcpy", "a message that nobody knows"); return Some(vec![]); }
                    Some(n) if q.front() == Some(&9) => {
                        if !clip { clip = true; cx.vm().log(5, "scrcpy", "clipboard text from the computer is ignored"); }
                        let k = q.len().min(n);
                        q.drain(..k);
                        skip = n - k;
                        if skip > 0 { return if over() || rx.shut.get() { Some(vec![]) } else { None }; }
                    }
                    Some(n) if n <= q.len() => return Some(q.drain(..n).collect()),
                    // (what has come of a message is for the next process)
                    _ => return if over() || rx.shut.get() { Some(vec![]) } else { None },
                }
            }
        }).await;
        if b.is_empty() { break; }
        // the app that this was meant for goes
        if over() { continue; }
        let i = |at: usize| i32::from_be_bytes(b[at..at + 4].try_into().unwrap());
        let (kind, action) = (b[0], *b.get(1).unwrap_or(&0) as i32);
        if kind == 17 { c.fresh.set(true); continue; }
        if !matches!(kind, 0 | 1 | 2 | 4) || matches!(kind, 0 | 4) && action > 1 { continue; }
        let mut hit = (0, 0., 0.);
        if kind == 2 {
            let (who, x, y, of) = (u64::from_be_bytes(b[2..10].try_into().unwrap()), i(10) as f32, i(14) as f32, (i(18) >> 16 & 0xffff, i(18) & 0xffff));
            let (w, h) = { let s = &cx.vm().ext.fw.screen; (s.w, s.h) };
            // without a film the dots are those of the screen; what was meant for another picture than this one would hit something else
            let at = if !c.o.video { Some((x, y)) } else if of == c.size.get() && of == fit(w, h, c.o.max) { Some((x * w as f32 / of.0 as f32, y * h as f32 / of.1 as f32)) } else { None };
            hit = match (action, finger, at) {
                (0, None, Some((x, y))) => (0, x, y),
                (1..=3, Some(f), Some((x, y))) if f.0 == who => (action, x, y),
                (1..=3, Some(f), None) if f.0 == who => (3, f.1, f.2),
                // there is one finger
                _ => continue,
            };
            finger = matches!(hit.0, 0 | 2).then_some((who, hit.1, hit.2));
        }
        if let Ok(mut r) = cx.m().robot() {
            match kind { 0 => r.board(action, i(2), i(10)), 1 => r.text(&String::from_utf8_lossy(&b[5..])), 2 => r.touch(hit.0, hit.1, hit.2), _ => r.board(action, 4, 0) }
        }
    }
    if cx.leaving() && !c.over.get() && !rx.shut.get() { return next_process(&cx, &c, "control", [0; 3]).await; }
    // nobody holds it any more
    if let (Some((_, x, y)), Ok(mut r)) = (finger, cx.m().robot()) { r.touch(3, x, y); }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The size of the film, as the server that is meant here makes it: no side is longer than that, and both are multiples of 8
    #[test]
    fn how_large_it_is() {
        for (w, h, max, want) in [(720, 1280, 1280, (720, 1280)), (720, 1280, 0, (720, 1280)), (720, 1280, 640, (360, 640)), (1280, 720, 640, (640, 360)), (1080, 2400, 1280, (576, 1280)), (2340, 1080, 1280, (1280, 592)), (540, 960, 1280, (544, 960)), (1001, 1001, 0, (1000, 1000))] { assert_eq!(fit(w, h, max), want, "{w}x{h}, {max}"); }
    }
    /// Every message is taken as a whole, wherever the bytes were cut.
    #[test]
    fn messages() {
        let text = [&[1, 0, 0, 0, 3][..], b"abc"].concat();
        let all = [(vec![0; 14], 14), (text, 8), ([&[2][..], &[0; 31]].concat(), 32), (vec![4, 0], 2), (vec![17], 1), ([&[9][..], &[0; 9], &[0, 0, 0, 2], b"ab"].concat(), 16), (b"\x10\x03+id".to_vec(), 5)];
        for (m, n) in &all {
            assert_eq!(long(m), Some(*n), "{m:?}");
            for k in 0..m.len() { assert!(long(&m[..k]).is_none_or(|n| n > k), "{:?}", &m[..k]); }
        }
        // nobody waits for the end of one that there is not, or that cannot be true; clipboard text may be longer than MOST
        assert_eq!(long(&[99, 0, 0]), Some(0));
        assert_eq!(long(&[1, 0x7f, 0, 0, 0]), Some(0));
        assert_eq!(long(&[9, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0x20, 0]), Some(14 + 0x2000));
    }
    /// As many pictures as the screen can have, or fewer if that is what somebody wants, and always as many bytes in a second.
    #[test]
    fn how_often() {
        let p = |s: &str| parse(&format!("4.0 audio=false tunnel_forward=true{s}").split(' ').map(String::from).collect::<Vec<_>>()).unwrap().1;
        for (s, a_second) in [("", 60), (" max_fps=60", 60), (" max_fps=120", 60), (" max_fps=0", 60), (" max_fps=30", 30), (" max_fps=10", 10)] {
            let o = p(s);
            assert_eq!((1e9 / o.pace as f64).round() as u32, a_second, "{s}");
            assert_eq!(room(o.pace), if a_second == 60 { 24 << 10 } else { 48 << 10 }, "{s}");
        }
    }
    #[test]
    fn what_it_is_asked_for() {
        let p = |s: &str| parse(&s.split(' ').map(String::from).collect::<Vec<_>>());
        // typical client options
        let (n, o) = p("4.0 scid=1a2b3c4d log_level=info audio=false tunnel_forward=true max_size=1280 max_fps=60 video_codec_options=i-frame-interval=10 clipboard_autosync=false").unwrap();
        assert_eq!((&n[..], o.max, o.video, o.control, o.dummy, o.device, o.stream, o.frame, o.due), ("scrcpy_1a2b3c4d", 1280, true, true, true, true, true, true, None));
        let (_, o) = p("4.0 scid=00000001 audio=false video=false tunnel_forward=true send_dummy_byte=false send_stream_meta=false send_frame_meta=false send_device_meta=false").unwrap();
        assert!(!(o.video || o.dummy || o.device || o.stream || o.frame) && o.control);
        let (n, o) = p("4.1 audio=false tunnel_forward=true raw_stream=true max_fps=10 due=3").unwrap();
        assert_eq!((&n[..], o.dummy || o.device || o.stream || o.frame, o.pace, o.due), ("scrcpy", false, 100_000_000, Some(3)));
        for (s, why) in [("3.3 audio=false tunnel_forward=true", "The server version (4.0) does not match the client (3.3)"), ("4.0 tunnel_forward=true", "audio=false"), ("4.0 audio=false", "tunnel_forward=true"), ("4.0 audio=false tunnel_forward=true video_codec=h265", "video_codec=h265"), ("4.0 audio=false tunnel_forward=true new_display=", "new_display"), ("4.0 audio", "audio"), ("4.0 max_size=big", "max_size=big")] { let e = p(s).unwrap_err(); assert!(e.contains(why), "{s}: {e}"); }
    }
}
