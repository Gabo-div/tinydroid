//! System UI without a process: the status bar, the bar at the bottom, toasts and the application
//! error card are drawn by the compositor itself, on top of all windows.
use crate::gfx::canvas::*;
use crate::gfx::geom::*;
use crate::gfx::paint::*;
use crate::vm::*;
use std::rc::Rc;

#[derive(Default)]
pub struct Ui { pub bar: u8, foot: Foot, edge: Option<Edge>, pub text: (String, String), pub toast: Option<(String, u64)>, pub at: u64, /* say how many pictures there were in the last second */ pub meter: bool, /* and nothing about memory */ pub bare: bool, /* what it says about that */ ram: [u64; 3], /* notifications */ pub notes: u32, /* the clock has twelve hours */ pub noon: bool, /* it begins on the right */ pub back: bool, seen: (u32, u64) }
pub fn bar_h(vm: &Vm) -> i32 { 24 * vm.ext.fw.screen.dpi / 160 }

/// The bar at the bottom, as the system services want it (tinydroid/Wm.bars)
#[derive(Default, Clone, Copy, PartialEq)]
struct Foot { /* 0 none, 1 a handle, 2 buttons */ kind: u8, dark: bool, /* the keyboard is there: Back closes it */ down: bool, /* the button that a finger is on, 0: none */ held: u8 }
/// Somebody swipes in from a side to go back: from the right, at this height, so far. Whoever lets go now goes back, or not.
#[derive(Clone, Copy, PartialEq)]
struct Edge { right: bool, y: f32, far: f32, back: bool }
fn number<T: std::str::FromStr + Default>(s: &str, i: usize) -> T { s.split(' ').nth(i).and_then(|x| x.parse().ok()).unwrap_or_default() }
/// The handle, and what it needs to be seen on anything
fn handle(w: i32, h: i32, dpi: i32) -> Rect { let d = dpi as f32 / 160.; Rect::new(w as f32 / 2. - 36. * d, h as f32 - 8. * d, w as f32 / 2. + 36. * d, h as f32 - 6. * d) }
/// Where the row of buttons begins and how wide each is: a third of a phone, and side by side in the middle of a wide screen. Home is in the middle, so the last third is empty.
fn row(w: i32, dpi: i32) -> (f32, f32) { let one = (w as f32 / 3.).min(120. * dpi as f32 / 160.); (w as f32 / 2. - 1.5 * one, one) }
/// What a finger is on in a bar with buttons: 1 Back, 2 Home, 0 nothing. `back`: one begins to read on the right.
fn button(w: i32, h: i32, dpi: i32, back: bool, x: f32, y: f32) -> u8 {
    let (l, one) = row(w, dpi);
    if y < h as f32 - 48. * dpi as f32 / 160. || x < l || x >= l + 3. * one { return 0; }
    let i = (((x - l) / one) as u8).min(2);
    (if back { 3 - i } else { i + 1 }) % 3
}
pub fn button_at(vm: &Vm, x: f32, y: f32) -> u8 { let s = &vm.ext.fw.screen; button(s.w, s.h, s.dpi, vm.ext.fw.ui.back, x, y) }
fn foot_at(s: &super::view::Screen, kind: u8) -> IRect { match kind { 0 => IRect::new(0, 0, 0, 0), 1 => IRect::of(&handle(s.w, s.h, s.dpi).grow(2.)), _ => IRect::new(0, s.h - 48 * s.dpi / 160 - 1, s.w, s.h) } }
/// "kind dark down held"
pub fn foot(vm: &mut Vm, s: &str) {
    let k = Foot { kind: number(s, 0), dark: number::<u8>(s, 1) != 0, down: number::<u8>(s, 2) != 0, held: number(s, 3) };
    let was = std::mem::replace(&mut vm.ext.fw.ui.foot, k);
    if was != k { let s = &mut vm.ext.fw.screen; s.damage = s.damage.union(&foot_at(s, was.kind)).union(&foot_at(s, k.kind)); super::view::rt_schedule(vm); }
}
fn edge_at(s: &super::view::Screen, e: &Edge) -> IRect { let (d, y) = (s.dpi as f32 / 160., e.y); let w = 54. * d; let x = if e.right { s.w as f32 - w } else { 0. }; IRect::of(&Rect::new(x, y - 22. * d, x + w, y + 22. * d)) }
/// "right y far back", or nothing: the finger is gone
pub fn edge(vm: &mut Vm, s: &str) {
    let e = (!s.is_empty()).then(|| Edge { right: number::<u8>(s, 0) != 0, y: number(s, 1), far: number(s, 2), back: number::<u8>(s, 3) != 0 });
    let was = std::mem::replace(&mut vm.ext.fw.ui.edge, e);
    if was != e { let s = &mut vm.ext.fw.screen; for e in was.iter().chain(&e) { s.damage = s.damage.union(&edge_at(s, e)); } super::view::rt_schedule(vm); }
}

/// Refresh clock and memory readout; damages the bar when the text changed.
pub fn tick(vm: &mut Vm) {
    let now = vm.host.now();
    if let Some((_, t)) = &vm.ext.fw.ui.toast { if now >= *t { vm.ext.fw.ui.toast = None; let s = &mut vm.ext.fw.screen; s.damage = s.damage.union(&room(s)); super::view::rt_schedule(vm); } }
    if vm.ext.fw.ui.bar == 0 && !vm.ext.fw.ui.meter || now < vm.ext.fw.ui.at { return; }
    vm.ext.fw.ui.at = now + 1_000_000_000;
    let s = vm.host.wall_ms() / 1000;
    let m = ((s + crate::zone::offset(vm, s)) / 60).rem_euclid(1440);
    let clock = if vm.ext.fw.ui.noon { format!("{}:{:02}", (m / 60 + 11) % 12 + 1, m % 60) } else { format!("{:02}:{:02}", m / 60, m % 60) };
    let rate = vm.ext.fw.ui.meter.then(|| {
        let (n, since) = std::mem::replace(&mut vm.ext.fw.ui.seen, (vm.ext.fw.screen.seq, now));
        vm.ext.fw.screen.seq.wrapping_sub(n) as f64 * 1e9 / (now - since).max(1) as f64
    });
    // (the title of the window has it, too)
    let ram = (!vm.ext.fw.ui.bare).then(|| {
        let (own, files) = match vm.host.shown() { (0, _) => { let (r, p) = vm.host.rss_kb(); (if p != 0 { p } else { r }, 0) } s => s };
        let (was, is) = (vm.ext.fw.ui.ram, [own, files, super::web::memory(vm)]);
        vm.ext.fw.ui.ram = std::array::from_fn(|k| steady(was[k], is[k], [OWN, FILES, OWN][k]));
        vm.ext.fw.ui.ram.into()
    });
    let t = (clock, figures(rate, ram));
    if t != vm.ext.fw.ui.text { vm.ext.fw.ui.text = t; damage_bar(vm); }
}
/// What stands beside the clock, if somebody wants to see it: how many pictures there were in a second, and how much memory is used, in KiB: ours, what the computer keeps of files as
/// long as it has room, and what others need for us, which is not ours
fn figures(rate: Option<f64>, ram: Option<(u64, u64, u64)>) -> String {
    // the picture of this text does not count
    let rate = rate.map(|k| format!("{:.0} fps", if k < 1.5 { 0. } else { k }));
    let ram = ram.map(|(own, files, web)| [("", own, 1), ("cache ", files, 4096), ("web ", web, 1)].iter().filter(|x| x.1 >= x.2).map(|(n, kb, _)| format!("{n}{:.0} MB", *kb as f64 / 1024.)).collect::<Vec<_>>().join(" + "));
    [rate, ram].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ")
}
/// So much (KiB) our own memory, and that of files, has to be more or less before anybody hears of it
const OWN: u64 = 768;
const FILES: u64 = 3 << 10;
/// What people read about memory stays as it `was` until it is clearly something else.
fn steady(was: u64, is: u64, by: u64) -> u64 { if was != 0 && is != 0 && is.abs_diff(was) < (was / 64).max(by) { was } else { is } }
/// `n`: 12, 24, or 0 for what the language of the device has
pub fn hours(vm: &mut Vm, n: i32, back: bool) {
    use crate::natives::{bundle::{data, Chain}, world::Tag};
    let l = vm.props.iter().find(|p| p.0 == "persist.sys.locale").map_or(String::new(), |p| p.1.clone());
    vm.ext.fw.ui.noon = n == 12 || n != 24 && data(vm).and_then(|d| Chain::open(d, "", &Tag::parse(&l).id(), "en_US").find("calendar/gregorian/DateTimePatterns/1")?.first()).is_some_and(|p| !p.contains('H'));
    vm.ext.fw.ui.at = 0;
    if std::mem::replace(&mut vm.ext.fw.ui.back, back) != back { damage_bar(vm); }
}
pub fn damage_bar(vm: &mut Vm) { let h = bar_h(vm); let s = &mut vm.ext.fw.screen; s.damage = s.damage.union(&IRect::new(0, 0, s.w, h)); super::view::rt_schedule(vm); }
/// Where a notice can be, with up to eight lines
fn room(s: &super::view::Screen) -> IRect { IRect::new(0, (s.h - (90 + 19 * 8) * s.dpi / 160).max(0), s.w, s.h) }
pub fn toast(vm: &mut Vm, t: &str, ms: u64) { let at = vm.host.now() + ms * 1_000_000; vm.ext.fw.ui.toast = Some((t.into(), at)); let s = &mut vm.ext.fw.screen; s.damage = s.damage.union(&room(s)); super::view::rt_schedule(vm); }

/// Where `draw` may leave something now
pub fn places(vm: &Vm) -> Vec<IRect> {
    let (u, s) = (&vm.ext.fw.ui, &vm.ext.fw.screen);
    let mut v = vec![];
    if u.bar != 0 || u.meter { v.push(IRect::new(0, 0, s.w, bar_h(vm))); }
    if u.foot.kind != 0 { v.push(foot_at(s, u.foot.kind)); }
    if let Some(e) = &u.edge { v.push(edge_at(s, e)); }
    v.extend(super::soft::above_at(vm));
    if u.toast.is_some() { v.push(room(s)); }
    v
}
pub fn draw(vm: &mut Vm, r: &mut Ren, dmg: &IRect) {
    let (w, d) = (vm.ext.fw.screen.w as f32, vm.ext.fw.screen.dpi as f32 / 160.);
    let h = bar_h(vm);
    if vm.ext.fw.ui.bar != 0 && dmg.t < h {
        let c = if vm.ext.fw.ui.bar == 2 { 0xb300_0000 } else { 0xffff_ffff };
        let p = Paint { color: c, flags: F_AA, size: 13. * d, ..Default::default() };
        let base = h as f32 / 2. + 4.7 * d;
        let (a, b) = vm.ext.fw.ui.text.clone();
        let q: Vec<u16> = a.encode_utf16().collect();
        let run = super::text::shape(vm, &q, &p, None);
        // what is so wide and stands there, or on the other side
        let back = vm.ext.fw.ui.back;
        let side = |x: f32, own: f32| if back { w - x - own } else { x };
        r.text(&run, side(14. * d, run.width), base, &p);
        // somebody has something to say: a dot beside the clock
        if vm.ext.fw.ui.notes > 0 { let (x, y) = (side(20. * d + run.width, 6. * d), h as f32 / 2. - 3. * d); let mut o = Path::default(); o.oval(&Rect::new(x, y, x + 6. * d, y + 6. * d), true); r.path(&o, &p); }
        // battery outline and level
        let (bx, by) = (side(w - 14. * d - 9. * d, 8. * d), h as f32 / 2. - 6.5 * d);
        let mut o = Path::default();
        o.rrect(&Rect::new(bx, by + 1.5 * d, bx + 8. * d, by + 13. * d), &[(1.4 * d, 1.4 * d); 4], true);
        o.rect(&Rect::new(bx + 2.4 * d, by, bx + 5.6 * d, by + 1.5 * d), true);
        r.path(&o, &p);
        // wifi fan
        let (cx, cy) = (if back { bx + 22. * d } else { bx - 14. * d }, h as f32 / 2. + 5.5 * d);
        let mut f = Path::default();
        f.move_to(cx, cy);
        f.arc(&Rect::new(cx - 11.5 * d, cy - 11.5 * d, cx + 11.5 * d, cy + 11.5 * d), 225., 90., false);
        f.close();
        // pale when apps have no network
        let on = vm.props.iter().any(|p| p.0 == "tinydroid.net" && p.1 == "true");
        r.path(&f, &Paint { color: if on { c } else { c & 0xff_ffff | (c >> 24) * 3 / 10 << 24 }, ..p.clone() });
        if !b.is_empty() {
            let p2 = Paint { size: 11.5 * d, ..p.clone() };
            let q: Vec<u16> = b.encode_utf16().collect();
            let run = super::text::shape(vm, &q, &p2, None);
            r.text(&run, if back { cx + 14. * d } else { cx - 14. * d - run.width }, base - 0.6 * d, &p2);
        }
    }
    let (foot, back) = (vm.ext.fw.ui.foot, vm.ext.fw.ui.back);
    let s = &vm.ext.fw.screen;
    if foot.kind != 0 && !dmg.sect(&foot_at(s, foot.kind)).empty() {
        if foot.kind == 1 {
            let b = handle(s.w, s.h, s.dpi);
            let (rim, c) = if foot.dark { (0x40ff_ffff, 0xcc00_0000) } else { (0x4000_0000, 0xf0ff_ffff) };
            for (b, color) in [(b.grow(1.), rim), (b, c)] { let mut o = Path::default(); o.rrect(&b, &[(b.h() / 2., b.h() / 2.); 4], true); r.path(&o, &Paint { color, flags: F_AA, ..Default::default() }); }
        } else {
            let ((l, one), cy) = (row(s.w, s.dpi), s.h as f32 - 24. * d);
            let c = if foot.dark { 0xb300_0000 } else { 0xf0ff_ffff };
            for i in 1..=2u8 {
                let cx = l + one * if back { 3.5 - i as f32 } else { i as f32 - 0.5 };
                if foot.held == i { let mut o = Path::default(); o.rrect(&Rect::new(cx - 30. * d, cy - 18. * d, cx + 30. * d, cy + 18. * d), &[(18. * d, 18. * d); 4], true); r.path(&o, &Paint { color: c & 0xff_ffff | 0x3000_0000, flags: F_AA, ..Default::default() }); }
                let mut o = Path::default();
                match i {
                    // it points to where one comes from, or down to where the keyboard goes
                    1 => for (n, (x, y)) in [(-8f32, 0f32), (5., -7.5), (5., 7.5)].into_iter().enumerate() {
                        let (x, y) = if foot.down { (y, -x) } else if back { (-x, y) } else { (x, y) };
                        if n == 0 { o.move_to(cx + x * d, cy + y * d); } else { o.line_to(cx + x * d, cy + y * d); }
                    },
                    _ => o.oval(&Rect::new(cx - 7. * d, cy - 7. * d, cx + 7. * d, cy + 7. * d), true),
                }
                if i == 1 { o.close(); }
                let line = Paint { color: c, flags: F_AA, style: 1, width: 2. * d, cap: 1, join: 1, ..Default::default() };
                // as on a phone they have a shadow, for a page that is light there and does not say so
                if !foot.dark { r.path(&o, &Paint { color: 0x4000_0000, width: 3.5 * d, ..line.clone() }); }
                r.path(&o, &line);
            }
        }
    }
    if let Some(e) = vm.ext.fw.ui.edge.filter(|e| !dmg.sect(&edge_at(&vm.ext.fw.screen, e)).empty()) {
        // it comes out of the side with the finger, and then follows only a little
        let (far, side) = (e.far / d, if e.right { -1. } else { 1. });
        let cx = if e.right { w } else { 0. } + side * d * ((far / 32.).min(1.) * 44. - 20. + ((far - 32.).max(0.) * 0.05).min(8.));
        let (mut o, mut p) = (Path::default(), Path::default());
        o.oval(&Rect::new(cx - 18. * d, e.y - 18. * d, cx + 18. * d, e.y + 18. * d), true);
        r.path(&o, &Paint { color: 0xe620_2124, flags: F_AA, ..Default::default() });
        r.path(&o, &Paint { color: 0x40ff_ffff, flags: F_AA, style: 1, width: d, ..Default::default() });
        p.move_to(cx + side * 3. * d, e.y - 6. * d); p.line_to(cx - side * 3. * d, e.y); p.line_to(cx + side * 3. * d, e.y + 6. * d);
        r.path(&p, &Paint { color: if e.back { 0xffff_ffff } else { 0x70ff_ffff }, flags: F_AA, style: 1, width: 2.5 * d, cap: 1, join: 1, ..Default::default() });
    }
    if super::soft::above_at(vm).is_some_and(|a| !dmg.sect(&a).empty()) { super::soft::draw(vm, r); }
    // a game has the whole screen: how many pictures there are stands in a corner of it
    if vm.ext.fw.ui.bar == 0 && vm.ext.fw.ui.meter && dmg.t < h {
        let p = Paint { color: 0xffff_ffff, flags: F_AA, size: 12. * d, ..Default::default() };
        let q: Vec<u16> = vm.ext.fw.ui.text.1.encode_utf16().collect();
        let run = super::text::shape(vm, &q, &p, None);
        let mut o = Path::default();
        o.rrect(&Rect::new(6. * d, 3. * d, 22. * d + run.width, 21. * d), &[(9. * d, 9. * d); 4], true);
        r.path(&o, &Paint { color: 0x9900_0000, flags: F_AA, ..Default::default() });
        r.text(&run, 14. * d, 16.2 * d, &p);
    }
    if let Some((t, _)) = vm.ext.fw.ui.toast.clone() {
        let p = Paint { color: 0xffff_ffff, flags: F_AA, size: 14. * d, ..Default::default() };
        let q: Vec<u16> = t.encode_utf16().collect();
        // wrap by words
        let mut lines: Vec<Rc<crate::gfx::font::Run>> = vec![];
        let mut cur: Vec<u16> = vec![];
        for wd in q.split_inclusive(|c| *c == 32) {
            let mut n = cur.clone();
            n.extend_from_slice(wd);
            if super::text::shape(vm, &n, &p, None).width > w - 96. * d && !cur.is_empty() { lines.push(Rc::new(super::text::shape(vm, &cur, &p, None))); cur = wd.to_vec(); } else { cur = n; }
        }
        lines.push(Rc::new(super::text::shape(vm, &cur, &p, None)));
        let tw = lines.iter().map(|l| l.width).fold(0., f32::max);
        let lh = 19. * d;
        let (bw, bh) = (tw + 48. * d, lines.len() as f32 * lh + 26. * d);
        let (x, y) = ((w - bw) / 2., vm.ext.fw.screen.h as f32 - 64. * d - bh);
        let mut o = Path::default();
        o.rrect(&Rect::new(x, y, x + bw, y + bh), &[(24. * d, 24. * d); 4], true);
        r.path(&o, &Paint { color: 0xf0323_232, flags: F_AA, ..Default::default() });
        for (i, l) in lines.iter().enumerate() { r.text(l, (w - l.width) / 2., y + 13. * d + lh * i as f32 + 14.2 * d, &p); }
    }
}

#[cfg(test)]
mod tests {
    use super::{button, figures, handle, steady, FILES, OWN};
    #[test]
    fn the_handle_lies_inside_the_bar() {
        for (w, h, dpi) in [(1080, 2400, 420), (540, 960, 240), (960, 540, 240), (320, 480, 160)] {
            let (r, bar) = (handle(w, h, dpi), h as f32 - 16. * dpi as f32 / 160.);
            assert!(r.t - 1. > bar && r.b + 1. < h as f32 && r.h() >= 2. && r.l > 0. && (r.l + r.r - w as f32).abs() < 0.01, "{w}x{h}: {r:?}");
        }
    }
    #[test]
    fn each_button_has_its_part_of_the_bar() {
        for (w, h, dpi) in [(720, 1280, 320), (1080, 2400, 420), (540, 960, 240), (960, 540, 240), (320, 480, 160)] {
            let (dp, y) = (dpi as f32 / 160., h as f32 - 24. * dpi as f32 / 160.);
            for back in [false, true] {
                let mut row: Vec<(u8, i32)> = vec![];
                for x in 0..w { let b = button(w, h, dpi, back, x as f32 + 0.5, y); match row.last_mut() { Some(l) if l.0 == b => l.1 += 1, _ => row.push((b, 1)) } }
                row.retain(|b| b.0 != 0);
                // Back is where one begins to read
                assert_eq!(row.iter().map(|b| b.0).collect::<Vec<_>>(), if back { [2, 1] } else { [1, 2] }, "{w}x{h}");
                assert!(row.iter().all(|b| b.1 as f32 >= 80. * dp && b.1 as f32 <= 121. * dp), "{w}x{h}: {row:?}");
                // Home is in the middle, as on a phone, and there is nothing on the other side of it
                let other = w as f32 / 2. + if back { -81. } else { 81. } * dp;
                assert_eq!((button(w, h, dpi, back, w as f32 / 2., y), button(w, h, dpi, back, other, y), button(w, h, dpi, back, w as f32 / 2., h as f32 - 49. * dp)), (2, 0, 0));
            }
        }
    }
    #[test]
    fn what_stands_beside_the_clock() {
        assert_eq!(figures(None, Some((39_000, 0, 0))), "38 MB");
        // a few files are not worth a word
        assert_eq!(figures(None, Some((39_000, 4000, 0))), "38 MB");
        assert_eq!(figures(None, Some((39_000, 8 << 10, 140 << 10))), "38 MB + cache 8 MB + web 140 MB");
        assert_eq!(figures(Some(59.6), Some((39_000, 0, 140 << 10))), "60 fps   38 MB + web 140 MB");
        // the picture of this text does not count
        assert_eq!(figures(Some(1.2), None), "0 fps");
        assert_eq!(figures(None, None), "");
        // not every host knows how much it is
        assert_eq!(figures(Some(30.), Some((0, 0, 0))), "30 fps");
    }
    /// Whenever this is painted it takes some memory by itself, and gives it back a moment later: at rest that would be a new picture every second or two.
    #[test]
    fn a_number_that_stands_still() {
        assert_eq!([6600, 6800, 6500, 7100, 6000].map(|is| steady(6600, is, OWN)), [6600; 5]);
        assert_eq!((steady(6600, 7500, OWN), steady(6600, 5700, OWN), steady(0, 300, OWN)), (7500, 5700, 300));
        // in a big app something always comes and goes
        assert_eq!((steady(600 << 10, 605 << 10, OWN), steady(600 << 10, 610 << 10, OWN)), (600 << 10, 610 << 10));
        // the browser has ended
        assert_eq!(steady(500, 0, OWN), 0);
        // files are read, and leave again, all the time: they get a word when there are a lot of them, and not every now and then
        assert_eq!([3400, 4400, 3300, 5200, 2100].map(|is| steady(3400, is, FILES)), [3400; 5]);
        assert_eq!((steady(3400, 7000, FILES), steady(7000, 3400, FILES)), (7000, 3400));
    }
}
