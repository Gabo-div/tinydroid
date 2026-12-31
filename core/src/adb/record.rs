//! `screenrecord`: the screen as a film in a file (MP4, H.264, without sound). A picture comes when there is something new, and the film goes on when another app takes the
//! place of this process.
use super::sh::{Fds, Node, Part, Sh};
use super::*;
use crate::fw::lab::{Film, Shot, Wish};
use crate::gfx::geom::IRect;

const HELP: &str = "Usage: screenrecord [options] FILE

Films the screen into an MP4 file, until it is told to stop (Ctrl-C, kill -2) or the time is over.

--size WIDTHxHEIGHT   how large the film is (default: as the screen); a screen of another shape is in the middle of it
--bit-rate BITS       in a second, at most, e.g. 4M (default: 20M)
--time-limit SECONDS  at most and by default 180
--verbose, --help";
/// At least so long from one picture to the next, and after so long there is one that needs none before it (ns)
const PACE: u64 = 1_000_000_000 / 60;
const KEY: u64 = 10_000_000_000;
/// How the file begins: what it is, and at MDAT the part with the pictures. How long that is stands there at the end.
const HEAD: &[u8; 32] = b"\0\0\0\x18ftypmp42\0\0\0\0isommp42\0\0\0\0mdat";
const MDAT: u64 = 24;
/// (a place in the file has 32 bits)
const MOST: u64 = 4_000_000_000;
/// The first word if it began in the process before this one. After it: when (ns), and the whole path of the file
const GOES_ON: &str = "--go-on";

/// It is a program with a number of its own, also while somebody waits for it: one can see it, and any signal tells it to stop.
pub async fn run(sh: &Sh, a: &[String], fd: &Fds) -> i32 {
    let cx = &sh.cx;
    let say = async |c: i32, s: String| { fd.e.write(cx, format!("{s}\n").as_bytes()).await; c };
    let word = |i: usize| a.get(i).map_or("", |x| x.as_str());
    if sh.stays && word(1) == exec::WAIT { return exec::wait(cx, word(2).parse().unwrap_or(0)).await; }
    let on = sh.stays && word(1) == GOES_ON;
    if !on && cx.0.line.borrow().0 != a {
        if cx.leaving() {
            let mut w = a.to_vec();
            if let Ok(o) = parse(&a[1..]) { if let Some(x) = w.iter_mut().rev().find(|x| **x == o.file) { *x = sh.path(&o.file); } }
            return cx.follow(w).await;
        }
        let it = Node::Cmd(vec![], a.iter().map(|x| vec![Part::Quo(x.clone())]).collect(), vec![]);
        let (pid, _) = exec::beside(sh, &it, fd.clone()).await;
        return exec::wait(cx, pid).await;
    }
    let own = &a[if on { 4 } else { 1 }..];
    if own.iter().any(|x| x == "--help") { return say(0, HELP.into()).await; }
    let o = match parse(own) { Ok(o) => o, Err(e) => return say(2, e).await };
    // (`run-as`: an app may not see the others)
    if cx.vm().ext.files.watch.user.borrow().is_some() { return say(254, "ERROR: no display".into()).await; }
    let path = if on { word(3).to_string() } else { sh.path(&o.file) };
    let f = match File::open(cx, &path, if on { 2 } else { 0o1102 }, 0o644) { Ok(f) => f, Err(e) => return say(1, format!("Unable to open '{}': {}", o.file, strerror(e))).await };
    let screen = || { let s = &cx.vm().ext.fw.screen; (s.w, s.h) };
    let (w, h) = o.size.unwrap_or(screen());
    // the pictures so far, the size of all of them, the place of the next one, and when the first one was (ns)
    let (mut reel, mut size, mut at, mut t0) = (Reel::default(), (w & !1, h & !1), HEAD.len() as u64, 0);
    if on {
        let Some(x) = there(&f) else { return say(1, format!("Unable to go on with '{}'", o.file)).await };
        (reel, size, at) = x;
        t0 = word(2).parse().unwrap_or(0);
    }
    cx.0.real.set(true);
    let limit = o.limit as u64 * 1_000_000_000;
    let wish = |size| Wish { size, at: place(screen(), size), room: o.rate as usize / 8 / 60, pace: PACE, keys: KEY };
    let mut film = Film::new(cx.vm(), wish(size));
    let mut r = put(&f, 0, HEAD);
    fn write_shot(f: &File, reel: &mut Reel, at: &mut u64, t0: &mut u64, s: Shot) -> Result<(), i32> {
        let Shot { mut d, at: then, key } = s;
        if reel.sizes.is_empty() { *t0 = then; }
        let ms = ((then.saturating_sub(*t0) / 1_000_000) as u32).max(reel.times.last().map_or(0, |t| t + 1));
        // in a stream it begins with a mark, and here with its length
        let n = d.len() as u32;
        d[..4].copy_from_slice(&(n - 4).to_be_bytes());
        put(f, *at, &d)?;
        *at += n as u64;
        reel.sizes.push(n);
        reel.times.push(ms);
        if key { reel.keys.push(reel.sizes.len() as u32); }
        Ok(())
    }
    while r.is_ok() {
        let mut turned = vec![];
        let go = cx.until(|| {
            let (vm, any) = (cx.vm(), !reel.sizes.is_empty());
            let end = if any { t0 + limit } else { u64::MAX };
            if cx.leaving() { return Some(None); }
            // the device was turned: keep whatever the old lab already has
            if !film.borrow().fits(vm) { turned = film.borrow_mut().finish(); film = Film::new(vm, wish(size)); if !turned.is_empty() { return Some(None); } }
            let mut f = film.borrow_mut();
            // (nobody can look at a film without a picture; and what has been painted already is still a part of it)
            f.open = !(any && (cx.0.hits.get() != 0 || vm.host.now() >= end || at >= MOST));
            if !f.open && f.idle() { return Some(None); }
            match f.next(vm, false, u64::MAX) { Ok(s) => Some(Some(s)), Err(at) => { cx.again(if f.open { at.min(end) } else { at }); None } }
        }).await;
        if !turned.is_empty() { for s in turned { r = write_shot(&f, &mut reel, &mut at, &mut t0, s); if r.is_err() { break; } } continue; }
        let Some(s) = go else { break };
        r = write_shot(&f, &mut reel, &mut at, &mut t0, s);
    }
    // flush any pictures that were already painted before leaving
    if r.is_ok() && cx.leaving() { for s in film.borrow_mut().finish() { r = write_shot(&f, &mut reel, &mut at, &mut t0, s); if r.is_err() { break; } } }
    let end = cx.vm().host.now().saturating_sub(t0).min(limit) / 1_000_000;
    // (what there is can be seen, also if there was no room for more)
    let r = r.and(put(&f, at, &reel.moov(size, &film.borrow().head, end as u32))).and(put(&f, MDAT, &((at - MDAT) as u32).to_be_bytes()));
    f.close();
    if let Err(e) = r { return say(1, format!("Unable to write '{}': {}", o.file, strerror(e))).await; }
    if !cx.leaving() || cx.0.hits.get() != 0 { return 0; }
    cx.follow([&[a[0].clone(), GOES_ON.into(), t0.to_string(), path][..], own].concat()).await
}
/// All of it
fn put(f: &File, at: u64, b: &[u8]) -> Result<(), i32> { if f.write(at, b)? == b.len() { Ok(()) } else { Err(28) } }
/// What the process before this one has left: the pictures, their size, and the place for the next one
fn there(f: &File) -> Option<(Reel, (i32, i32), u64)> {
    let mut n = [0; 4];
    f.read(MDAT, &mut n).ok()?;
    let at = MDAT + u32::from_be_bytes(n) as u64;
    let mut b = vec![0; f.size().checked_sub(at).filter(|n| *n < 1 << 20)? as usize];
    f.read(at, &mut b).ok()?;
    let (reel, size) = Reel::read(&b)?;
    Some((reel, size, at))
}

/// What it is asked for. `rate`: bits in a second, `limit`: seconds
#[derive(Debug, PartialEq)]
struct Opts { size: Option<(i32, i32)>, rate: u32, limit: u32, file: String }
/// Or what is wrong with that
fn parse(a: &[String]) -> Result<Opts, String> {
    let (mut o, mut files, mut w) = (Opts { size: None, rate: 20_000_000, limit: 180, file: String::new() }, vec![], a.iter());
    while let Some(x) = w.next() {
        if x.len() < 2 || !x.starts_with('-') { files.push(x); continue; }
        let x = x.trim_start_matches('-');
        let (k, v) = x.split_once('=').map_or((x, None), |(k, v)| (k, Some(v)));
        if k == "verbose" { continue; }
        if !matches!(k, "size" | "bit-rate" | "time-limit") { return Err(format!("screenrecord: unknown option -- {k}")); }
        let v = v.or_else(|| w.next().map(|x| x.as_str())).ok_or_else(|| format!("screenrecord: option requires an argument -- {k}"))?;
        match k {
            "size" => o.size = Some(v.split_once('x').and_then(|(w, h)| Some((w.parse::<i32>().ok()? & !1, h.parse::<i32>().ok()? & !1))).filter(|s| can(*s)).ok_or_else(|| format!("Invalid size '{v}', must be width x height"))?),
            "bit-rate" => {
                let (n, by) = v.strip_suffix(['M', 'm']).map_or((v, 1), |n| (n, 1_000_000));
                o.rate = n.parse().ok().and_then(|n: u32| n.checked_mul(by)).ok_or_else(|| format!("Unrecognized value: {v}"))?;
                if !(100_000..=200_000_000).contains(&o.rate) { return Err(format!("Bit rate {}bps outside acceptable range [100000,200000000]", o.rate)); }
            }
            _ => { o.limit = v.parse().unwrap_or(0); if !(1..=180).contains(&o.limit) { return Err(format!("Time limit {}s outside acceptable range [1,180]", o.limit)); } }
        }
    }
    let [f] = files[..] else { return Err("Must specify output file (see --help).".into()) };
    o.file = f.clone();
    Ok(o)
}
/// Can a film have this size?
fn can((w, h): (i32, i32)) -> bool { (16..=4096).contains(&w) && (16..=4096).contains(&h) }
/// Where the screen lies in a film that may have another shape: all of it, in the middle. (Colours go by two dots.)
fn place((sw, sh): (i32, i32), (w, h): (i32, i32)) -> IRect {
    let (x, y) = if w * sh > h * sw { (h * sw / sh & !1, h) } else { (w, w * sh / sw & !1) };
    let (l, t) = ((w - x) / 2 & !1, (h - y) / 2 & !1);
    IRect::new(l, t, l + x, t + y)
}
/// The pictures that are in the file: how many bytes they have, when they come (ms), and which of them need none before them (the first one is 1)
#[derive(Default, Debug, PartialEq)]
struct Reel { sizes: Vec<u32>, times: Vec<u32>, keys: Vec<u32> }
impl Reel {
    /// What stands at the end of the file: what the film is, and where its pictures are. `head`: what a decoder has to know; `end`: the last one is seen until then (ms)
    fn moov(&self, (w, h): (i32, i32), head: &[u8], end: u32) -> Vec<u8> {
        /// Not turned, and as large as it is
        const SO: [u32; 9] = [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30];
        let part = |kind: &str, v: &[&[u8]]| { let v = v.concat(); [&(v.len() as u32 + 8).to_be_bytes()[..], kind.as_bytes(), &v].concat() };
        let n = |v: &[&[u32]]| v.concat().iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        let (w, h, many, end) = (w as u32, h as u32, self.sizes.len() as u32, self.times.last().map_or(0, |t| end.max(t + 1)));
        let long: Vec<u32> = self.times.iter().enumerate().flat_map(|(i, t)| [1, self.times.get(i + 1).unwrap_or(&end) - t]).collect();
        // two parts, each with a mark of four bytes before it
        let cut = head.windows(4).rposition(|x| x == [0, 0, 0, 1]).unwrap();
        let (sps, pps) = (&head[4..cut], &head[cut + 4..]);
        let sets = part("avcC", &[&[1, sps[1], sps[2], sps[3], 0xff, 0xe1], &(sps.len() as u16).to_be_bytes(), sps, &[1], &(pps.len() as u16).to_be_bytes(), pps]);
        let kind = part("avc1", &[&n(&[&[0, 1, 0, 0, 0, 0, w << 16 | h, 72 << 16, 72 << 16, 0]]), &[0, 1], &[0; 32], &[0, 24, 0xff, 0xff], &sets]);
        let tables = part("stbl", &[&part("stsd", &[&n(&[&[0, 1]]), &kind]), &part("stts", &[&n(&[&[0, many], &long])]), &part("stss", &[&n(&[&[0, self.keys.len() as u32], &self.keys])]),
            &part("stsc", &[&n(&[&[0, 1, 1, many, 1]])]), &part("stsz", &[&n(&[&[0, 0, many], &self.sizes])]), &part("stco", &[&n(&[&[0, 1, HEAD.len() as u32]])])]);
        let here = part("dinf", &[&part("dref", &[&n(&[&[0, 1]]), &part("url ", &[&n(&[&[1]])])])]);
        let media = part("mdia", &[&part("mdhd", &[&n(&[&[0, 0, 0, 1000, end, 0x55c4 << 16]])]), &part("hdlr", &[&n(&[&[0, 0]]), b"vide", &[0; 12], b"VideoHandle\0"]), &part("minf", &[&part("vmhd", &[&n(&[&[1, 0, 0]])]), &here, &tables])]);
        let track = part("trak", &[&part("tkhd", &[&n(&[&[7, 0, 0, 1, 0, end, 0, 0, 0, 0], &SO, &[w << 16, h << 16]])]), &media]);
        part("moov", &[&part("mvhd", &[&n(&[&[0, 0, 0, 1000, end, 1 << 16, 1 << 24, 0, 0], &SO, &[0, 0, 0, 0, 0, 0, 2]])]), &track])
    }
    /// The same the other way round, and the size of the film. The file lies where others can write, too.
    fn read(b: &[u8]) -> Option<(Reel, (i32, i32))> {
        let track = find(b, &["moov", "trak"])?;
        let table = |k: &str, skip: usize| Some(find(track, &["mdia", "minf", "stbl", k])?.chunks_exact(4).skip(skip).map(|x| u32::from_be_bytes(x.try_into().unwrap())).collect::<Vec<_>>());
        let [w0, w1, _, _, h0, h1, ..] = *find(track, &["tkhd"])?.last_chunk::<8>()?;
        let (size, mut t) = ((u16::from_be_bytes([w0, w1]) as i32, u16::from_be_bytes([h0, h1]) as i32), 0u32);
        let times = table("stts", 2)?.chunks_exact(2).map(|x| { let at = t; t = t.wrapping_add(x[1]); at }).collect();
        let r = Reel { sizes: table("stsz", 3)?, times, keys: table("stss", 2)? };
        let fits = r.sizes.len() == r.times.len() && r.times.is_sorted() && r.keys.iter().all(|k| (1..=r.sizes.len()).contains(&(*k as usize)));
        (fits && can(size)).then_some((r, size))
    }
}
/// A part of the file that is in others
fn find<'a>(mut b: &'a [u8], way: &[&str]) -> Option<&'a [u8]> {
    'way: for k in way {
        while let Some(h) = b.first_chunk::<8>() {
            let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
            let d = b.get(8..n)?;
            if h[4..] == *k.as_bytes() { b = d; continue 'way; }
            b = &b[n..];
        }
        return None;
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Result<Opts, String> { parse(&s.split(' ').map(String::from).collect::<Vec<_>>()) }
    #[test]
    fn what_it_is_asked_for() {
        // the words of agent-device
        assert_eq!(p("--bit-rate 8000000 /sdcard/a.mp4"), Ok(Opts { size: None, rate: 8_000_000, limit: 180, file: "/sdcard/a.mp4".into() }));
        assert_eq!(p("a.mp4 --size=361x640 --verbose --time-limit 2 --bit-rate=4M"), Ok(Opts { size: Some((360, 640)), rate: 4_000_000, limit: 2, file: "a.mp4".into() }));
        assert_eq!(p("a.mp4").map(|o| o.rate), Ok(20_000_000));
        let no = "Must specify output file (see --help).";
        for (s, e) in [("--verbose", no), ("a b", no), ("--size 12 a", "Invalid size '12', must be width x height"), ("--size 0x640 a", "Invalid size '0x640', must be width x height"), ("--size 99999x99999 a", "Invalid size '99999x99999', must be width x height"),
            ("--bit-rate 5 a", "Bit rate 5bps outside acceptable range [100000,200000000]"), ("--bit-rate 201M a", "Bit rate 201000000bps outside acceptable range [100000,200000000]"), ("--bit-rate 9999M a", "Unrecognized value: 9999M"), ("--bit-rate fast a", "Unrecognized value: fast"),
            ("--time-limit 0 a", "Time limit 0s outside acceptable range [1,180]"), ("--time-limit 181 a", "Time limit 181s outside acceptable range [1,180]"), ("--go-on 5 a", "screenrecord: unknown option -- go-on"), ("-x a", "screenrecord: unknown option -- x"), ("a --size", "screenrecord: option requires an argument -- size")] { assert_eq!(p(s), Err(e.into()), "{s}"); }
    }
    /// A film has one size, however the device is held.
    #[test]
    fn where_the_screen_is() {
        for (screen, film, want) in [((720, 1280), (720, 1280), [0, 0, 720, 1280]), ((720, 1280), (360, 640), [0, 0, 360, 640]), ((1280, 720), (720, 1280), [0, 438, 720, 842]), ((720, 1280), (1280, 720), [438, 0, 842, 720]), ((1080, 2400), (720, 1280), [72, 0, 648, 1280])] {
            let r = place(screen, film);
            assert_eq!([r.l, r.t, r.r, r.b], want, "{screen:?} {film:?}");
        }
        for (sw, sh) in [(540, 960), (1001, 701), (2340, 1080), (64, 64)] { for (w, h) in [(16, 16), (176, 144), (722, 1282), (4096, 2304)] {
            let r = place((sw, sh), (w, h));
            assert!(r.l >= 0 && r.t >= 0 && r.r <= w && r.b <= h && r.w() > 0 && r.h() > 0 && (r.l | r.t | r.w() | r.h()) & 1 == 0, "{sw}x{sh} {w}x{h}: {r:?}");
            assert!((r.w() * sh - r.h() * sw).abs() <= 2 * sw.max(sh) && (r.w() + 2 > w || r.h() + 2 > h), "{sw}x{sh} {w}x{h}: {r:?}");
        } }
    }
    /// What one process writes at the end of the file is what the next one goes on with.
    #[test]
    fn what_the_file_says() {
        let head = [&[0, 0, 0, 1, 0x67, 66, 0xe0, 31, 9, 9][..], &[0, 0, 0, 1, 0x68, 7]].concat();
        let r = Reel { sizes: vec![900, 20, 70_000, 5], times: vec![0, 33, 500, 10_500], keys: vec![1, 4] };
        let b = r.moov((720, 1280), &head, 11_000);
        assert_eq!((u32::from_be_bytes(b[..4].try_into().unwrap()) as usize, &b[4..8]), (b.len(), &b"moov"[..]));
        // a decoder is told of the stream without the marks between its parts
        let has = |x: &[u8]| b.windows(x.len()).any(|w| w == x);
        assert!(has(b"avcC\x01\x42\xe0\x1f\xff\xe1\0\x06\x67\x42\xe0\x1f\x09\x09\x01\0\x02\x68\x07") && !has(&[0, 0, 0, 1, 0x67]));
        assert_eq!(Reel::read(&b), Some((r, (720, 1280))));
        let none = Reel::default();
        assert_eq!(Reel::read(&none.moov((360, 640), &head, 0)), Some((none, (360, 640))));
        // somebody else has been at it
        for n in 0..b.len() { assert!(Reel::read(&b[..n]).is_none(), "{n}"); }
        for i in 0..b.len() { let mut c = b.clone(); c[i] ^= 0xff; let _ = Reel::read(&c); }
    }
}
