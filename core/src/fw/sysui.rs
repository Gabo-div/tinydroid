//! System UI without a process: the status bar, toasts and the application
//! error card are drawn by the compositor itself, on top of all windows.
use crate::gfx::canvas::*;
use crate::gfx::geom::*;
use crate::gfx::paint::*;
use crate::vm::*;
use std::rc::Rc;

#[derive(Default)]
pub struct Ui { pub bar: u8, pub text: (String, String), pub toast: Option<(String, u64)>, pub at: u64, /* say how many pictures there were in the last second */ pub meter: bool, /* and nothing about memory */ pub bare: bool, /* what it says about that */ ram: [u64; 3], /* notifications */ pub notes: u32, /* the clock has twelve hours */ pub noon: bool, /* it begins on the right */ pub back: bool, seen: (u32, u64) }
pub fn bar_h(vm: &Vm) -> i32 { 24 * vm.ext.fw.screen.dpi / 160 }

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
    use super::{figures, steady, FILES, OWN};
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
