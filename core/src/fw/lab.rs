//! Somebody films the screen (adb/scrcpy.rs, adb/record.rs). The compositor paints what has changed onto a sheet (`film` in view.rs), and that is all that the app waits for. What
//! becomes of it happens beside the app, on a helper (hands.rs): the sheet is made smaller, if the film is, and written down as H.264, while the app works on its next picture. Where
//! there is no helper it is done at once, and then the app has at least as much of the time as that takes.
use super::view::rt_schedule;
use crate::gfx::damage::{few, shift, Area, Plan};
use crate::gfx::fit::{self, Fit};
use crate::gfx::geom::IRect;
use crate::h264::enc::Encoder;
use crate::hands;
use crate::vm::Vm;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

/// What he wants. `size`: of his pictures, `at`: where the screen is in them (around that it is black), `room`: about so many bytes for each. In ns, `pace`: from one to the next, `keys`: from one that needs
/// none before it to the next one of that kind.
#[derive(Clone)]
pub struct Wish { pub size: (i32, i32), pub at: IRect, pub room: usize, pub pace: u64, pub keys: u64 }
/// A picture, when the screen looked like that (ns), and whether it needs none before it
pub struct Shot { pub d: Vec<u8>, pub at: u64, pub key: bool }

/// `head`: what a decoder has to know first. `open`: he takes the next one as soon as it is there; otherwise nothing is begun for him. `of`: the size of the screen. `secret`: windows that are black for him. `last`: when he
/// took one (ns).
pub struct Film { pub wish: Wish, pub head: Vec<u8>, pub open: bool, of: (i32, i32), sight: Sight, secret: Vec<u64>, beat: Beat, last: Option<u64>, fresh: bool, lab: Arc<Lab> }
/// When the next picture may be painted: so many ns after the last one, on the average
struct Beat { next: u64, pace: u64 }
impl Beat {
    /// The pictures of an app do not come at even times, and those that come a little early must not cost him every other one.
    fn from(&self) -> u64 { self.next.saturating_sub(self.pace / 4) }
    /// One is painted now.
    fn begin(&mut self, now: u64) { self.next = if now > self.next + self.pace { now } else { self.next } + self.pace; }
}
impl Film {
    pub fn new(vm: &mut Vm, wish: Wish) -> Rc<RefCell<Film>> {
        let of = (vm.ext.fw.screen.w, vm.ext.fw.screen.h);
        let lab = Lab::new(&wish, of);
        let (head, beat) = (held(&lab.desk).e.head(), Beat { next: 0, pace: wish.pace });
        let f = Rc::new(RefCell::new(Film { wish, head, open: true, of, sight: Sight::new(of), secret: vec![], beat, last: None, fresh: false, lab: Arc::new(lab) }));
        vm.ext.fw.screen.films.push(Rc::downgrade(&f));
        f
    }
    /// Is it of this screen? Not after that was turned, or if its helper broke.
    pub fn fits(&self, vm: &Vm) -> bool { self.of == (vm.ext.fw.screen.w, vm.ext.fw.screen.h) && !held(&self.lab.book).broken }
    /// There is something new on the screen, and these windows must not be in a picture of it.
    pub fn hears(&mut self, new: &Plan, secret: &[u64]) {
        self.sight.hears(new);
        // (nothing else has to change for that. What is black here is something else on the screen, and may have gone another way there)
        if self.secret != secret || !secret.is_empty() && !new.copy.is_empty() { self.secret = secret.to_vec(); self.sight.lost(); }
    }
    /// If he wants a picture now `paint` gets the parts that he does not have yet, and the memory for them: where the corner of the screen is in it, and the bytes from one line to the next. Returns whether he did.
    pub fn paint(&mut self, vm: &mut Vm, paint: impl FnOnce(&mut Vm, &[IRect], *mut u8, usize)) -> bool {
        let now = vm.host.now();
        if !self.open || !self.sight.new || now < self.beat.from() || held(&self.lab.book).full { return false; }
        {
            let (mut s, long, k) = (held(&self.lab.sheet), self.of.0 as usize * 4, self.sight.step());
            let at = s.px.as_mut_ptr();
            // SAFETY: the sheet has all of the screen, and so has whatever a plan says
            if !k.gone.is_empty() { unsafe { shift(at, long, 4, k.way, &k.gone); } }
            if !k.paint.is_empty() { paint(vm, &k.paint, at, long); }
            s.way = k.way;
            s.new.extend(k.gone.into_iter().chain(k.paint));
        }
        let done = vm.host.now();
        self.develop(vm, now, |b| b.full = true);
        // painting on the app's thread still counts toward its share of the time
        self.beat.next = self.beat.next.max(done + done.saturating_sub(now));
        true
    }
    /// Another picture, for this reason: it shows what is there now.
    fn develop(&mut self, vm: &mut Vm, now: u64, why: impl FnOnce(&mut Book)) {
        self.beat.begin(now);
        { let mut b = held(&self.lab.book); b.at = now; why(&mut b); }
        self.go(vm, now);
    }
    /// The lab goes to work, if it is not at it and there is something to do.
    fn go(&mut self, vm: &mut Vm, from: u64) {
        if !held(&self.lab.book).begins() { return; }
        let lab = self.lab.clone();
        if hands::ahead(vm, Box::new(move || lab.work(hands::ring, true))) { return; }
        self.lab.work(|| (), false);
        let now = vm.host.now();
        self.beat.next = self.beat.next.max(now + (now - from));
    }
    /// The next picture. If there is none yet: when it is worth to ask again (ns; 0: now, the compositor has something to do that it did not have before). `fresh`: he wants one that needs none before it, whatever
    /// there is to see; after `still` without any he gets the last one once more.
    pub fn next(&mut self, vm: &mut Vm, fresh: bool, still: u64) -> Result<Shot, u64> {
        let now = vm.host.now();
        if fresh { self.fresh = true; }
        if self.fresh && held(&self.lab.book).last.is_some() {
            if now < self.beat.from() { return self.done(vm, now).ok_or(self.beat.from()); }
            self.fresh = false;
            self.develop(vm, now, |b| (b.again, b.key) = (true, true));
        }
        if let Some(s) = self.done(vm, now) { return Ok(s); }
        // who makes one says so when it is there. If that gets lost he looks for himself
        let soon = now + 100_000_000;
        if !self.open { return Err(soon); }
        let was = vm.ext.fw.rt_at;
        let (busy, full, rough) = { let b = held(&self.lab.book); (b.busy, b.full, b.rough) };
        // (as long as there is no window it has nothing to show him, and it looks by itself when one comes)
        if self.sight.new && vm.ext.fw.stack.iter().any(|s| !s.ghost) && !full {
            if now < self.beat.from() { return Err(self.beat.from()); }
            rt_schedule(vm);
        }
        if busy { return Err(soon); }
        let later = self.last.map_or(u64::MAX, |t| t.saturating_add(still));
        if self.last.is_some() && (now >= later || rough && !self.sight.new) {
            if now < self.beat.next { return Err(self.beat.next); }
            self.develop(vm, now, |b| b.again = true);
            return self.done(vm, now).ok_or(soon);
        }
        Err(if vm.ext.fw.rt_at != was { 0 } else { later })
    }
    /// Is nothing on its way to him?
    pub fn idle(&self) -> bool { let b = held(&self.lab.book); b.broken || !b.busy && !b.full && b.shots.is_empty() }
    /// Finish on this thread whatever is still in the lab, without dropping painted pictures on a turn or process change.
    pub fn finish(&mut self) -> Vec<Shot> {
        let mut out = vec![];
        loop {
            // locking `desk` waits for any running helper to finish its current step
            let _wait = held(&self.lab.desk);
            drop(_wait);
            out.extend(held(&self.lab.book).shots.drain(..));
            if !held(&self.lab.book).wants() { return out; }
            self.lab.work(|| (), false);
        }
    }
    fn done(&mut self, vm: &mut Vm, now: u64) -> Option<Shot> {
        let s = held(&self.lab.book).shots.pop_front()?;
        self.last = Some(now);
        // there is room for another one
        self.go(vm, now);
        Some(s)
    }
}

/// How the sheet differs from the screen. `right`: here it shows the same; `gone`: here it will, as soon as what lies `way` before has come here. All the rest has to be painted. `new`: is there any difference?
struct Sight { all: IRect, right: Area, gone: Area, way: (i32, i32), new: bool }
/// What makes the sheet what the screen shows: `gone` gets what lies `way` before it, then `paint` is painted
struct Step { way: (i32, i32), gone: Vec<IRect>, paint: Vec<IRect> }
impl Sight {
    fn new(of: (i32, i32)) -> Sight { Sight { all: IRect::new(0, 0, of.0, of.1), right: Area::default(), gone: Area::default(), way: (0, 0), new: true } }
    /// Nothing that is there is right any more.
    fn lost(&mut self) { (self.right, self.gone, self.way, self.new) = (Area::default(), Area::default(), (0, 0), true); }
    /// The screen has changed like this.
    fn hears(&mut self, new: &Plan) {
        if new.copy.is_empty() && new.paint.is_empty() { return; }
        self.new = true;
        if !new.copy.is_empty() {
            // Only one way at a time: what has gone another one before, or none, and goes this one now is painted
            let (from, way) = if self.gone.0.is_empty() { (&self.right, (0, 0)) } else { (&self.gone, self.way) };
            self.gone = Area(new.copy.iter().flat_map(|c| from.0.iter().map(move |r| c.sect(&r.by(new.v.0, new.v.1)))).filter(|r| !r.empty()).collect());
            self.way = (way.0 + new.v.0, way.1 + new.v.1);
            for r in &new.copy { self.right.cut(r); }
        }
        for r in &new.paint { self.right.cut(r); self.gone.cut(r); }
        // back where it was
        if self.way == (0, 0) { self.right.0.append(&mut self.gone.0); }
        // splinters are painted
        for a in [&mut self.right, &mut self.gone] { a.0.retain(|r| r.w() >= 16 && r.h() >= 4); if a.0.len() > 64 { a.0.sort_by_key(|r| -(r.w() as i64 * r.h() as i64)); a.0.truncate(64); } }
    }
    fn step(&mut self) -> Step {
        let mut left = Area(vec![self.all]);
        for r in self.right.0.iter().chain(&self.gone.0) { left.cut(r); }
        let mut paint = Area::default();
        for r in left.0 { paint.add(r); }
        let s = Step { way: self.way, gone: std::mem::take(&mut self.gone.0), paint: paint.apart() };
        (self.right, self.way, self.new) = (Area(vec![self.all]), (0, 0), false);
        s
    }
}

/// Whoever broke while he had it has left nothing half done that matters
fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
/// The two sides of it share the sheet, which only one of them has at a time (`Book::full`), and the book.
struct Lab { wish: Wish, of: (i32, i32), sheet: Mutex<Sheet>, desk: Mutex<Desk>, book: Mutex<Book> }
/// The screen as he has it, which parts of that are new, and how far they have moved
struct Sheet { px: Vec<u8>, new: Vec<IRect>, way: (i32, i32) }
/// What only the one needs who makes the pictures. `fit`: if they are not as large as the screen; `strip`: lines of one macroblock
struct Desk { e: Encoder, fit: Option<(Fit, Vec<u32>)>, strip: Vec<u8> }
/// `busy`: somebody is at work, and looks here again before he stops. `full`: there is something new on the sheet. `again`: another picture is wanted even if there is not; `key`: and it is to need none before it.
/// `at`: when the screen looked like that. `last`: the last one that needed none; `rough`: one more would be better than the last one. `shots`: those that are done
#[derive(Default)]
struct Book { busy: bool, broken: bool, full: bool, again: bool, key: bool, at: u64, last: Option<u64>, rough: bool, shots: VecDeque<Shot> }
/// So many pictures wait for him at most. He is not there at every moment, but what waits here is old when he sees it.
const WAIT: usize = 2;
impl Book {
    fn wants(&self) -> bool { !self.broken && (self.full || self.again) && self.shots.len() < WAIT }
    fn begins(&mut self) -> bool { let go = !self.busy && self.wants(); self.busy |= go; go }
}
impl Lab {
    fn new(wish: &Wish, of: (i32, i32)) -> Lab {
        let ((w, h), at) = (wish.size, &wish.at);
        let fit = (wish.size != of).then(|| (Fit::sharp(), vec![0; fit::room(at.w()).div_ceil(4)]));
        Lab { wish: wish.clone(), of, sheet: Mutex::new(Sheet { px: vec![0; of.0 as usize * of.1 as usize * 4], new: vec![], way: (0, 0) }), desk: Mutex::new(Desk { e: Encoder::new(w as usize, h as usize), fit, strip: vec![] }), book: Default::default() }
    }
    /// Until there is nothing left to do. `ring`: the other side looks at the book.
    fn work(self: &Arc<Lab>, ring: fn(), yield_if_busy: bool) {
        struct Guard<'a>(&'a Lab, fn(), bool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                if !self.2 {
                    let mut b = held(&self.0.book);
                    (b.busy, b.broken) = (false, true);
                    drop(b);
                    (self.1)();
                }
            }
        }
        let mut guard = Guard(self, ring, false);
        let desk = &mut *held(&self.desk);
        loop {
            let (full, at, key) = {
                let mut b = held(&self.book);
                if !b.wants() { b.busy = false; guard.2 = true; return; }
                let key = std::mem::take(&mut b.key) || b.last.is_none_or(|t| b.at >= t.saturating_add(self.wish.keys));
                if key { b.last = Some(b.at); }
                b.again = false;
                (b.full, b.at, key)
            };
            if full {
                desk.read(&mut held(&self.sheet), &self.wish, self.of);
                // the app can paint its next picture
                held(&self.book).full = false;
                ring();
            }
            let d = desk.e.next(key, self.wish.room);
            { let mut b = held(&self.book); b.rough = desk.e.rough(); b.shots.push_back(Shot { d, at, key }); }
            ring();
            // let another waiting helper job (e.g. photo decode) go first when there is only one helper
            if yield_if_busy && held(&self.book).wants() {
                let next = self.clone();
                if hands::yield_job(Box::new(move || next.work(ring, true))) { guard.2 = true; return; }
            }
        }
    }
}
impl Desk {
    /// What is new on the sheet, whole macroblocks at a time
    fn read(&mut self, s: &mut Sheet, wish: &Wish, of: (i32, i32)) {
        let ((w, h), at, line) = (wish.size, wish.at, of.0 as usize * 4);
        let grid = |r: IRect| IRect::new(r.l & !15, r.t & !15, (r.r + 15 & !15).min(w), (r.b + 15 & !15).min(h));
        let new = std::mem::take(&mut s.new);
        let Some((fit, mem)) = &mut self.fit else {
            for r in few(new.into_iter().map(grid).collect()) { self.e.put(r.l as usize, r.t as usize, r.w() as usize, r.h() as usize, &s.px[r.t as usize * line + r.l as usize * 4..], line); }
            return self.e.moved(s.way.0, s.way.1);
        };
        // (a pixel has something of its neighbours, too)
        let there = |r: IRect| grid(IRect::new(at.l + r.l * at.w() / of.0 - 1, at.t + r.t * at.h() / of.1 - 1, at.l + r.r * at.w() / of.0 + 2, at.t + r.b * at.h() / of.1 + 2).sect(&at));
        for r in few(new.into_iter().map(there).collect()) {
            let long = r.w() as usize * 4;
            for t in (r.t..r.b).step_by(16) {
                let part = IRect::new(r.l, t, r.r, (t + 16).min(r.b));
                let i = part.sect(&at);
                self.strip.clear();
                self.strip.resize(long * part.h() as usize, 0);
                if !i.empty() {
                    let to = &mut self.strip[(i.t - t) as usize * long + (i.l - r.l) as usize * 4..];
                    // SAFETY: the sheet has all of the screen, `mem` as much as `room` says, and the part lies in the strip
                    unsafe { fit.draw(mem.as_mut_ptr() as *mut u8, s.px.as_ptr(), line, of, (at.w(), at.h()), [i.l - at.l, i.t - at.t, i.r - at.l, i.b - at.t], to.as_mut_ptr(), long); }
                }
                self.e.put(r.l as usize, t as usize, r.w() as usize, part.h() as usize, &self.strip, long);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: u64 = 1_000_000;
    /// The way it is made smaller here
    fn shrink(px: &[u32], from: (i32, i32), to: (i32, i32), part: &IRect) -> Vec<u8> {
        let (mut mem, mut o) = (vec![0u32; fit::room(to.0).div_ceil(4)], vec![0; (part.w() * part.h()) as usize * 4]);
        unsafe { Fit::sharp().draw(mem.as_mut_ptr() as *mut u8, px.as_ptr() as *const u8, from.0 as usize * 4, from, to, [part.l, part.t, part.r, part.b], o.as_mut_ptr(), part.w() as usize * 4); }
        o
    }
    /// A film that is smaller than the screen: each of its pixels is the mean of those in its place, and a part of it is what the whole has there.
    #[test]
    fn smaller() {
        let px: Vec<u32> = (0..12 * 8).map(|i: u32| (i % 12 * 20) | (i / 12 * 30) << 8 | 0xff40_0000).collect();
        let whole = shrink(&px, (12, 8), (6, 4), &IRect::new(0, 0, 6, 4));
        for y in 0..4usize { for x in 0..6usize { assert_eq!(whole[(y * 6 + x) * 4..][..4], [(x * 40 + 10) as u8, (y * 60 + 15) as u8, 0x40, 255], "{x} {y}"); } }
        let part = shrink(&px, (12, 8), (6, 4), &IRect::new(2, 1, 5, 3));
        for y in 0..2 { assert_eq!(part[y * 12..][..12], whole[((y + 1) * 6 + 2) * 4..][..12]); }
        // sizes that do not go into each other: nothing is left out and nothing is read that is not there
        for (w, h) in [(5, 3), (12, 8), (7, 8), (13, 9), (1, 1)] { let s = shrink(&px, (12, 8), (w, h), &IRect::new(0, 0, w, h)); assert_eq!(s.len(), (w * h * 4) as usize); assert!(s.chunks(4).all(|p| p[2] == 0x40 && p[3] == 255)); }
    }
    /// A film of a screen, without a device around it
    struct Set { of: (i32, i32), lab: Arc<Lab>, stream: Vec<u8>, n: usize }
    impl Set {
        fn new(of: (i32, i32), size: (i32, i32), at: IRect, keys: u64) -> Set { let w = Wish { size, at, room: 48 << 10, pace: 0, keys }; let lab = Arc::new(Lab::new(&w, of)); let stream = held(&lab.desk).e.head(); Set { of, lab, stream, n: 0 } }
        /// The app paints this part in one colour. False: it has to wait
        fn paint(&self, r: IRect, c: [u8; 3], at: u64) -> bool {
            if held(&self.lab.book).full { return false; }
            { let mut s = held(&self.lab.sheet); for y in r.t..r.b { for x in r.l..r.r { s.px[((y * self.of.0 + x) * 4) as usize..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]); } } s.new.push(r); }
            let mut b = held(&self.lab.book);
            (b.full, b.at) = (true, at);
            true
        }
        fn work(&self) { if held(&self.lab.book).begins() { self.lab.work(|| (), false); } }
        fn take(&mut self) -> Option<(u64, bool)> { let s = held(&self.lab.book).shots.pop_front()?; self.stream.extend(&s.d); self.n += 1; Some((s.at, s.key)) }
        /// The last picture that a decoder makes of it has this brightness at these points, as far as one can see (a film does not have every pixel as it was)
        fn shows(&self, at: &[((usize, usize), u8)]) {
            let mut d = crate::video::Decoder::new();
            d.push(&self.stream, 0);
            d.drain();
            let all: Vec<_> = std::iter::from_fn(|| d.frame()).collect();
            assert_eq!(all.len(), self.n);
            let f = all.last().unwrap();
            f.look();
            let (o, st) = f.plane(0);
            for ((x, y), want) in at { let is = f.px[o + y * st + x]; assert!(is.abs_diff(*want) <= 3, "{x},{y}: {is}, not {want}"); }
        }
    }
    const ALL: IRect = IRect::new(0, 0, 160, 96);
    /// What a decoder has of a grey
    fn grey(v: u32) -> u8 { (16 + (v * 219 + 127) / 255) as u8 }
    /// Two pictures wait for whoever films, and one is on the sheet. The app has to wait then, and nothing that it has painted gets lost.
    #[test]
    fn somebody_who_is_slow() {
        let mut s = Set::new((160, 96), (160, 96), ALL, u64::MAX);
        for k in 0..3 { assert!(s.paint(ALL, [80 * k as u8; 3], k * MS), "{k}"); s.work(); }
        assert!(!s.paint(ALL, [255; 3], 9 * MS));
        s.work();
        assert_eq!((s.take(), s.take(), s.take()), (Some((0, true)), Some((MS, false)), None));
        s.work();
        assert_eq!((s.take(), s.take()), (Some((2 * MS, false)), None));
        assert!(s.paint(ALL, [255; 3], 9 * MS));
        s.work();
        assert_eq!(s.take(), Some((9 * MS, false)));
        s.shows(&[((5, 5), 235), ((150, 90), 235)]);
        // the lab rests
        assert!(!held(&s.lab.book).begins());
    }
    /// It needs one before it unless somebody asks for another one, or the last of that kind is long ago; and it comes again if nothing is new.
    #[test]
    fn beginnings() {
        let mut s = Set::new((160, 96), (160, 96), ALL, 10 * MS);
        let mut keys = vec![];
        for k in 0..8 {
            if k == 3 { held(&s.lab.book).key = true; }
            assert!(s.paint(IRect::new(16, 16, 32, 32), [k as u8 * 30; 3], k * 3 * MS));
            s.work();
            if s.take().unwrap().1 { keys.push(k); }
        }
        assert_eq!(keys, [0, 3, 7]);
        { let mut b = held(&s.lab.book); (b.again, b.at) = (true, 22 * MS); }
        s.work();
        assert_eq!(s.take(), Some((22 * MS, false)));
        s.shows(&[((20, 20), grey(210)), ((3, 3), 16)]);
    }
    /// The screen in the middle of a film of another shape and half as large, and only a part of it is new.
    #[test]
    fn in_the_middle() {
        let mut s = Set::new((160, 96), (96, 64), IRect::new(8, 8, 88, 56), u64::MAX);
        s.paint(ALL, [255; 3], 0);
        s.work();
        s.take();
        s.paint(IRect::new(40, 40, 80, 56), [0; 3], MS);
        s.work();
        s.take();
        s.shows(&[((2, 30), 16), ((50, 3), 16), ((92, 60), 16), ((10, 10), 235), ((86, 54), 235), ((30, 30), 16), ((45, 34), 16), ((24, 26), 235), ((52, 40), 235)]);
    }
    /// Another thread does it while the app paints: all of it arrives, one after the other.
    #[test]
    fn beside_the_app() {
        let mut s = Set::new((160, 96), (160, 96), ALL, u64::MAX);
        let (mut painted, mut taken) = (0, vec![]);
        while taken.len() < 200 {
            if painted < 200 && s.paint(IRect::new(0, 0, 160, 48), [painted as u8; 3], painted) { painted += 1; }
            if held(&s.lab.book).begins() {
                std::thread::scope(|t| { t.spawn(|| s.lab.work(|| (), false)); if painted < 200 && s.paint(IRect::new(0, 0, 160, 48), [painted as u8; 3], painted) { painted += 1; } });
            }
            while let Some(p) = s.take() { taken.push(p.0); }
        }
        assert_eq!(taken, (0..200).collect::<Vec<_>>());
        s.shows(&[((9, 9), grey(199))]);
    }
    /// Things move on the screen and others come, and he takes a picture now and then: it is always what the screen shows. What has only moved since then was not painted for that.
    #[test]
    fn what_has_moved() {
        let (w, h) = (64i32, 90i32);
        let all = IRect::new(0, 0, w, h);
        let mut r = 0x1234_5678_9abc_def1u64;
        let mut next = move |n: i32| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; (r >> 20) as i32 % n };
        let each = |r: &IRect, f: &mut dyn FnMut(usize)| for y in r.t..r.b { for x in r.l..r.r { f((y * w + x) as usize); } };
        let mut fresh = 0u32;
        let mut screen: Vec<u32> = (0..(w * h) as u32).map(|v| { fresh = v; v }).collect();
        let (mut sheet, mut s, mut painted, mut again) = (vec![u32::MAX; (w * h) as usize], Sight::new((w, h)), 0, 0);
        for turn in 0..3000 {
            // a list between two bars goes up or down, a page goes to the side, or nothing moves
            let (b, v) = match turn / 50 % 4 { 0 => (IRect::new(0, 10, w, 80), (0, next(9) - 4)), 1 => (all, (next(15) - 7, 0)), 2 => (IRect::new(0, 0, w, 70), (0, next(3) - 1)), _ => (all, (0, 0)) };
            let mut no = Area::default();
            for _ in 0..next(4) { let (x, y) = (next(w), next(h)); no.add(IRect::new(x, y, x + 1 + next(20), y + 1 + next(9)).sect(&all)); }
            let to = b.sect(&b.by(v.0, v.1));
            let plan = if v == (0, 0) { Plan { v, copy: vec![], paint: no.apart() } } else {
                let mut c = Area(vec![to]);
                for r in &no.0 { c.cut(r); }
                let mut p = Area(vec![b]);
                p.cut(&to);
                for r in no.0 { p.add(r); }
                Plan { v, copy: c.0, paint: p.apart() }
            };
            let was = screen.clone();
            for r in &plan.copy { each(r, &mut |i| screen[i] = was[(i as i32 - v.1 * w - v.0) as usize]); }
            for r in &plan.paint { each(r, &mut |i| { fresh += 1; screen[i] = fresh; }); }
            s.hears(&plan);
            if next(3) == 0 { continue; }
            let k = s.step();
            let had: std::collections::HashSet<u32> = sheet.iter().copied().collect();
            if !k.gone.is_empty() { unsafe { shift(sheet.as_mut_ptr() as *mut u8, w as usize * 4, 4, k.way, &k.gone); } }
            for r in &k.paint { each(r, &mut |i| { painted += 1; again += had.contains(&screen[i]) as i32; sheet[i] = screen[i]; }); }
            assert!(sheet == screen, "picture {turn}");
        }
        assert!(again * 4 < painted, "{painted} painted, and {again} of them were there, if only somewhere else");
    }
    /// An app has a picture for every beat of the screen, but not to the ms.
    #[test]
    fn how_many() {
        let e = 1_000_000_000 / 60;
        for (a_second, want) in [(60, 600), (30, 300), (20, 200), (10, 100)] {
            let (mut b, mut r, mut n) = (Beat { next: 0, pace: 1_000_000_000 / a_second }, 7u64, 0);
            for k in 1..=600 {
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let now = 5_000 * MS + k * e + (r >> 33) % (7 * MS) - 3 * MS;
                if now >= b.from() { b.begin(now); n += 1; }
            }
            assert!((want - 2..=want + 2).contains(&n), "{a_second} a second: {n} of {want}");
        }
    }
    /// A panic in the helper marks the lab broken instead of leaving `busy` stuck forever.
    #[test]
    fn a_broken_lab_clears_busy() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static ONCE: AtomicBool = AtomicBool::new(true);
        let s = Set::new((160, 96), (160, 96), ALL, u64::MAX);
        s.paint(ALL, [100; 3], 0);
        assert!(held(&s.lab.book).begins());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            s.lab.work(|| if ONCE.swap(false, Ordering::Relaxed) { panic!("boom") }, false);
        }));
        assert!(r.is_err());
        let b = held(&s.lab.book);
        assert!(!b.busy && b.broken && !b.wants());
    }
}
