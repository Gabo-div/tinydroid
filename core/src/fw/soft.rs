//! The keyboard on the screen: which keys it has, which one a finger means, how all of that looks. When it comes and into which field it writes is java/tinydroid/Soft.java.
use super::view::{Content, SurfRc};
use crate::gfx::canvas::*;
use crate::gfx::font::Run;
use crate::gfx::geom::*;
use crate::gfx::paint::*;
use crate::vm::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key { Char(char), Shift, Back, Enter, To(Page) }
/// What a field is for: words, an address of e-mail or of a page, a number, one for a phone, a day or a time
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Kind { #[default] Text, Mail, Web, Number, Phone, Date }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Page { #[default] Letters, Signs, More }
/// What somebody has said about capitals. Without a word the field decides (`auto`).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Shift { #[default] No, Small, Once, Lock }
/// Key codes for what is no letter: Java gets them as negative numbers
const DEL: i32 = -67;
const ENTER: i32 = -66;

#[derive(Default)]
pub struct Soft { s: Weak<RefCell<super::view::Surf>>, node: Option<Rc<RefCell<Node>>>, w: f32, h: f32, d: f32, kind: Kind, page: Page, shift: Shift, auto: bool, dark: bool, action: u8, keys: Vec<(Key, Rect)>, /* which finger is on which key */ down: Vec<(i32, Option<usize>)>, /* when shift was tapped, if nothing came after it */ tap: Option<u64>, /* somebody writes Spanish */ es: bool, more: Option<More> }
/// What comes up above a key that is held: others of its kind, each as wide as the key. `who`: the finger, `at`: the one that it means
#[derive(Clone, PartialEq)]
struct More { who: i32, all: Vec<char>, r: Rect, at: Option<usize> }
/// The others of a kind, the one that is wanted most first
fn others(c: char) -> &'static str {
    match c {
        'a' => "áàâäãåæª", 'c' => "çćč", 'e' => "éèêëēę", 'i' => "íìîïī", 'l' => "ł", 'n' => "ñń", 'o' => "óòôöõøœº", 's' => "ßśš", 'u' => "úùûüū", 'y' => "ýÿ", 'z' => "žźż",
        '.' => "?¿!¡:;…", '?' => "¿", '!' => "¡", '$' => "€£¥¢", '-' => "–—", '"' => "“”«»", '\'' => "‘’", _ => "",
    }
}
/// (one that would become two stays as it is)
fn upper(c: char) -> char { let mut u = c.to_uppercase(); match (u.next(), u.next()) { (Some(u), None) => u, _ => c } }
/// How soon the second tap on shift has to come that keeps the capitals, in ms
const TWICE: u64 = 400;
impl Kind {
    /// `InputType`: a class, and which one of it
    fn of(ty: u32) -> Kind { match (ty & 15, ty & 0xff0) { (1, 0x20 | 0xd0) => Kind::Mail, (1, 0x10) => Kind::Web, (2, _) => Kind::Number, (3, _) => Kind::Phone, (4, _) => Kind::Date, _ => Kind::Text } }
}
/// The rows of a page: how wide each key is, in tenths of the keyboard
fn rows(kind: Kind, page: Page, es: bool) -> [Vec<(Key, f32)>; 4] {
    use Key::*;
    let each = |s: &str, w: f32| s.chars().map(|c| (Char(c), w)).collect::<Vec<_>>();
    let between = |a: (Key, f32), s: &str, b: (Key, f32)| { let mut v = vec![a]; v.extend(each(s, 1.)); v.push(b); v };
    let last = |to: Page, a: char, b: char| vec![(To(to), 1.5), (Char(a), 1.), (Char(' '), 5.), (Char(b), 1.), (Enter, 1.5)];
    let pad = |s: &str| { let mut r = s.split(' ').map(|r| r.chars().map(|c| (match c { '<' => Back, '>' => Enter, '_' => Char(' '), c => Char(c) }, 2.5)).collect()); std::array::from_fn(|_| r.next().unwrap()) };
    match (kind, page) {
        (Kind::Number, _) => pad("123< 456- 789_ ,0.>"),
        (Kind::Phone, _) => pad("123< 456+ 789_ *0#>"),
        (Kind::Date, _) => pad("123< 456/ 789: -0_>"),
        (_, Page::Letters) => [each("qwertyuiop", 1.), each(if es { "asdfghjklñ" } else { "asdfghjkl" }, 1.), between((Shift, 1.5), "zxcvbnm", (Back, 1.5)), last(Page::Signs, match kind { Kind::Mail => '@', Kind::Web => '/', _ => ',' }, '.')],
        (_, Page::Signs) => [each("1234567890", 1.), each("@#$_&-+()/", 1.), between((To(Page::More), 1.5), "*\"':;!?", (Back, 1.5)), last(Page::Letters, ',', '.')],
        (_, Page::More) => [each("~`|•√π÷×¶∆", 1.), each("£¢€¥^°={}\\", 1.), between((To(Page::Signs), 1.5), "%©®™✓[]", (Back, 1.5)), last(Page::Letters, '<', '>')],
    }
}
/// `on`: what stands on `deep`
struct Colors { ground: u32, key: u32, side: u32, pressed: u32, ink: u32, deep: u32, on: u32 }
fn colors(dark: bool) -> Colors {
    if dark { Colors { ground: 0xff20_2124, key: 0xff3c_4043, side: 0xff2d_3034, pressed: 0xff5f_6368, ink: 0xffe8_eaed, deep: 0xff8a_b4f8, on: 0xff20_2124 } } else { Colors { ground: 0xffe8_eaed, key: 0xffff_ffff, side: 0xffcf_d3d9, pressed: 0xffb4_bac1, ink: 0xff20_2124, deep: 0xff1a_73e8, on: 0xffff_ffff } }
}
impl Soft {
    /// `w` and `h` are those of the keys alone, `d` says how many pixels a dp has.
    fn begin(&mut self, w: f32, h: f32, d: f32, ty: u32) { *self = Soft { s: self.s.clone(), node: self.node.take(), w, h, d, kind: Kind::of(ty), dark: self.dark, action: self.action, es: self.es, ..Default::default() }; self.turn(Page::Letters); }
    fn turn(&mut self, page: Page) {
        self.page = page;
        self.keys.clear();
        for (i, r) in rows(self.kind, page, self.es).iter().enumerate() {
            let mut x = (10. - r.iter().map(|k| k.1).sum::<f32>()) / 2.;
            for (k, w) in r { self.keys.push((*k, Rect::new(x * self.w / 10., i as f32 * self.h / 4., (x + w) * self.w / 10., (i + 1) as f32 * self.h / 4.))); x += w; }
        }
    }
    fn big(&self) -> bool { match self.shift { Shift::No => self.auto, Shift::Small => false, _ => true } }
    fn auto(&mut self, on: bool) { self.auto = on; }
    /// The key that is nearest, unless the finger has left the keyboard
    fn at(&self, x: f32, y: f32) -> Option<usize> {
        if y < -self.h / 4. { return None; }
        let far = |r: &Rect| { let (a, b) = ((r.l - x).max(x - r.r).max(0.), (r.t - y).max(y - r.b).max(0.)); a * a + b * b };
        (0..self.keys.len()).min_by(|a, b| far(&self.keys[*a].1).total_cmp(&far(&self.keys[*b].1)))
    }
    /// As it is written now. Signs stay what they are.
    fn cased(&self, c: char) -> char { if self.page == Page::Letters && self.big() { upper(c) } else { c } }
    fn write(&mut self, c: char, out: &mut Vec<i32>) {
        out.push(self.cased(c) as i32);
        if self.page == Page::Letters && c.is_alphabetic() && self.shift != Shift::Lock { (self.shift, self.auto) = (Shift::No, false); }
        if c == ' ' && self.page != Page::Letters { self.turn(Page::Letters); }
    }
    fn press(&mut self, k: usize, ms: u64, out: &mut Vec<i32>) {
        let tap = self.tap.take();
        match self.keys[k].0 {
            Key::Char(c) => self.write(c, out),
            Key::Shift => { self.shift = if tap.is_some_and(|t| ms < t + TWICE) { Shift::Lock } else { self.tap = Some(ms); if !self.big() { Shift::Once } else if self.auto { Shift::Small } else { Shift::No } }; }
            Key::To(p) => self.turn(p),
            Key::Enter => out.push(ENTER),
            Key::Back => out.push(DEL),
        }
    }
    /// This finger means its key for good, or what has come up above it. The key that takes back has done its work already.
    fn lift(&mut self, who: i32, k: Option<usize>, ms: u64, out: &mut Vec<i32>) {
        if let Some(m) = self.more.take_if(|m| m.who == who) { self.tap = None; if let Some(i) = m.at { self.write(m.all[i], out); } return; }
        if let Some(k) = k.filter(|k| self.keys[*k].0 != Key::Back) { self.press(k, ms, out); }
    }
    /// The last finger that has come down has been there for a while.
    fn open(&mut self) {
        let Some(&(who, Some(k))) = self.down.last() else { return };
        let (Key::Char(c), r) = self.keys[k] else { return };
        let (mut all, w): (Vec<char>, f32) = (others(c).chars().collect(), r.w());
        if all.is_empty() { return; }
        // so many of them go to the left that the rest has room, and the first one stays above the finger
        let left = ((r.l + all.len() as f32 * w - self.w) / w - 0.01).ceil().max(0.);
        let first = all.remove(0);
        all.insert(left as usize, first);
        let l = r.l - left * w;
        self.more = Some(More { who, r: Rect::new(l, r.t - self.h / 4., l + all.len() as f32 * w, r.t), all, at: Some(left as usize) });
    }
    /// 0 down, 1 up, 2 move, 3 cancel, -1: some time has passed, -2: there is no keyboard any more. What comes of it: letters, and key codes below 0
    fn touch(&mut self, action: i32, who: i32, x: f32, y: f32, ms: u64) -> Vec<i32> {
        let mut out = vec![];
        let held = |s: &Soft, k: Option<usize>| k.is_some_and(|k| s.keys[k].0 == Key::Back);
        let me = self.down.iter().position(|f| f.0 == who);
        match (action, me) {
            (0, _) => {
                // whoever types fast has the next finger down before the last one is up
                for (who, k) in std::mem::take(&mut self.down) { self.lift(who, k, ms, &mut out); }
                let k = self.at(x, y);
                if held(self, k) { self.press(k.unwrap(), ms, &mut out); }
                self.down.push((who, k));
            }
            (2, Some(_)) if self.more.as_ref().is_some_and(|m| m.who == who) => {
                let (m, near) = (self.more.as_mut().unwrap(), self.h / 4.);
                let n = m.all.len();
                // whoever wants none of them leaves them, up or down
                m.at = (y > m.r.t - near && y < m.r.b + 2. * near).then(|| (((x - m.r.l) * n as f32 / m.r.w()).max(0.) as usize).min(n - 1));
            }
            (2, Some(i)) => if !held(self, self.down[i].1) { let k = self.at(x, y).filter(|k| self.keys[*k].0 != Key::Back); self.down[i].1 = k; },
            (1, Some(i)) => { let (_, k) = self.down.remove(i); self.lift(who, k, ms, &mut out); }
            (3, Some(i)) => { self.down.remove(i); self.more.take_if(|m| m.who == who); }
            (-1, _) => if self.down.iter().any(|f| held(self, f.1)) { out.push(DEL); } else if self.more.is_none() { self.open(); },
            (-2, _) => { self.down.clear(); self.more = None; }
            _ => {}
        }
        out
    }
    /// What the keyboard looks like now. `text` makes a line of it.
    fn picture(&self, foot: f32, mut text: impl FnMut(&str, &Paint) -> Run) -> Vec<Op> {
        let ink = |color: u32| Paint { color, flags: F_AA, ..Default::default() };
        let Colors { ground, key, side, pressed, ink: ink_, deep, on } = colors(self.dark);
        let d = self.d;
        let mut ops = vec![Op::Rect(Rect::new(0., 0., self.w, self.h + foot), Rc::new(ink(ground)))];
        let pads = matches!(self.kind, Kind::Number | Kind::Phone | Kind::Date);
        let [key, side, pressed, deep] = [key, side, pressed, deep].map(|c| Rc::new(ink(c)));
        for (i, (k, r)) in self.keys.iter().enumerate() {
            let (gx, gy) = (3. * d, (self.h / 4. * 0.08).min(5. * d));
            let b = Rect::new(r.l + gx, r.t + gy, r.r - gx, r.b - gy);
            let fill = if self.down.iter().any(|f| f.1 == Some(i)) { &pressed } else { match k { Key::Char(_) => &key, Key::Enter => &deep, _ => &side } };
            ops.push(Op::RRect(b, 6. * d, 6. * d, fill.clone()));
            let (cx, cy) = ((b.l + b.r) / 2., (b.t + b.b) / 2.);
            // letters shrink with keys that are low, on a device that lies
            let size = |dp: f32| (dp * d).min(b.h() * 0.55);
            let mut say = |s: &str, dp: f32| { let p = Paint { size: size(dp), ..ink(ink_) }; let r = text(s, &p); let x = cx - r.width / 2.; ops.push(Op::Text(Rc::new(r), x, cy + p.size * 0.355, Rc::new(p))); };
            let icon = match k {
                Key::Char(' ') if !pads => continue,
                Key::Char(' ') => { say("␣", 20.); continue; }
                Key::Char(c) => { say(self.cased(*c).encode_utf8(&mut [0; 4]), if pads { 26. } else { 22. }); continue; }
                Key::To(p) => { say(match p { Page::Letters => "ABC", Page::Signs => "?123", Page::More => "=\\<" }, 15.); continue; }
                Key::Shift => SHIFT, Key::Back => BACK, Key::Enter => match self.action { 2 => GO, 3 => FIND, 4 => SEND, 5 => NEXT, 6 => DONE, 7 => BEFORE, _ => RETURN },
            };
            let u = size(24.) / 24.;
            let color = if *k == Key::Enter && fill.color != pressed.color { on } else { ink_ };
            let mut p = Path::default();
            for l in icon { let at = |q: &(i8, i8)| (cx + (q.0 as f32 / 2. - 12.) * u, cy + (q.1 as f32 / 2. - 12.) * u); let s = at(&l[0]); p.move_to(s.0, s.1); for q in &l[1..] { let q = at(q); p.line_to(q.0, q.1); } if l[0] == l[l.len() - 1] { p.close(); } }
            if *k == Key::Shift && self.shift == Shift::Lock { p.move_to(cx - 3.5 * u, cy + 9. * u); p.line_to(cx + 3.5 * u, cy + 9. * u); }
            let p = Rc::new(p);
            ops.push(Op::Path(p.clone(), Rc::new(Paint { style: 1, width: 2. * u, cap: 1, join: 1, ..ink(color) })));
            if *k == Key::Shift && self.big() { ops.push(Op::Path(p, Rc::new(ink(color)))); }
        }
        ops
    }
}
/// Icons: lines on a square of 48 by 48. One that ends where it began is closed.
type Icon = &'static [&'static [(i8, i8)]];
const SHIFT: Icon = &[&[(24, 8), (9, 24), (17, 24), (17, 36), (31, 36), (31, 24), (39, 24), (24, 8)]];
const BACK: Icon = &[&[(18, 11), (42, 11), (42, 37), (18, 37), (6, 24), (18, 11)], &[(24, 18), (35, 30)], &[(35, 18), (24, 30)]];
const RETURN: Icon = &[&[(38, 13), (38, 25), (12, 25)], &[(20, 17), (12, 25), (20, 33)]];
const GO: Icon = &[&[(10, 24), (38, 24)], &[(27, 13), (38, 24), (27, 35)]];
const FIND: Icon = &[&[(20, 10), (27, 13), (30, 20), (27, 27), (20, 30), (13, 27), (10, 20), (13, 13), (20, 10)], &[(28, 28), (39, 39)]];
const SEND: Icon = &[&[(7, 9), (41, 24), (7, 39), (12, 24), (7, 9)], &[(12, 24), (24, 24)]];
const NEXT: Icon = &[&[(8, 24), (32, 24)], &[(22, 14), (32, 24), (22, 34)], &[(39, 13), (39, 35)]];
const BEFORE: Icon = &[&[(40, 24), (16, 24)], &[(26, 14), (16, 24), (26, 34)], &[(9, 13), (9, 35)]];
const DONE: Icon = &[&[(10, 25), (20, 35), (39, 15)]];

/// Something about it is new: so is its picture.
fn paint(vm: &mut Vm) {
    let k = std::mem::take(&mut vm.ext.fw.soft);
    if let Some(s) = k.s.upgrade() {
        let (w, h) = { let s = s.borrow(); (s.w, s.h) };
        let ops = k.picture(h as f32 - k.h, |t, p| super::text::shape(vm, &t.encode_utf16().collect::<Vec<_>>(), p, None));
        if let Some(n) = &k.node { let mut n = n.borrow_mut(); (n.r, n.b, n.valid) = (w, h, true); crate::gfx::damage::replaced(&mut n, Rc::new(ops), vm.ext.fw.screen.round); }
        s.borrow_mut().dirty = true;
        super::view::rt_schedule(vm);
    }
    vm.ext.fw.soft = k;
}
/// Where the letters above a key that is held are on the screen. They can lie higher than the keyboard, so they are not in its surface: the compositor draws them above everything (sysui.rs).
pub fn above(vm: &Vm) -> Option<Rect> {
    let k = &vm.ext.fw.soft;
    let (m, s) = (k.more.as_ref()?, k.s.upgrade()?);
    let (x, y) = { let s = s.borrow(); (s.x, (vm.ext.fw.screen.h - s.h) as f32) };
    Some(Rect::new(m.r.l + x, m.r.t + y, m.r.r + x, m.r.b + y))
}
/// With what lies around them
pub fn above_at(vm: &Vm) -> Option<IRect> { above(vm).map(|r| IRect::of(&r.grow(4. * vm.ext.fw.soft.d))) }
pub fn draw(vm: &mut Vm, r: &mut Ren) {
    let Some(b) = above(vm) else { return };
    let k = std::mem::take(&mut vm.ext.fw.soft);
    if let Some(m) = &k.more {
        let (c, d, w) = (colors(k.dark), k.d, b.w() / m.all.len() as f32);
        let mut round = |b: Rect, by: f32, color: u32| { let mut o = Path::default(); o.rrect(&b, &[(by * d, by * d); 4], true); r.path(&o, &Paint { color, flags: F_AA, ..Default::default() }); };
        round(b.grow(d), 9., 0x4000_0000);
        round(b, 8., c.key);
        if let Some(i) = m.at { let x = b.l + i as f32 * w; round(Rect::new(x, b.t, x + w, b.b).grow(-3. * d), 6., c.deep); }
        for (i, l) in m.all.iter().enumerate() {
            let p = Paint { color: if m.at == Some(i) { c.on } else { c.ink }, flags: F_AA, size: (22. * d).min(b.h() * 0.5), ..Default::default() };
            let t = super::text::shape(vm, &k.cased(*l).encode_utf16(&mut [0; 2]).to_vec(), &p, None);
            r.text(&t, b.l + (i as f32 + 0.5) * w - t.width / 2., (b.t + b.b) / 2. + p.size * 0.355, &p);
        }
    }
    vm.ext.fw.soft = k;
}
pub fn register(n: &mut Nats) {
    n.class("Ltinydroid/Soft;");
    // the surface, InputType, EditorInfo.imeOptions, how high the bar below it is, dark, anew, Spanish
    n.n("set", |vm, a| {
        let h = super::view::native_of(vm, a.r(0), "mNativeObject");
        if h == 0 { return Ok(0); }
        let s: &SurfRc = super::view::sf(h);
        let d = vm.ext.fw.screen.dpi as f32 / 160.;
        // (IME_FLAG_NO_ENTER_ACTION, IME_MASK_ACTION)
        let action = if a.u(2) & 0x4000_0000 != 0 { 0 } else { a.u(2) as u8 };
        let k = &mut vm.ext.fw.soft;
        let (w, h) = { let s = s.borrow(); (s.w as f32, (s.h - a.i(3)) as f32) };
        if k.s.as_ptr() != Rc::as_ptr(s) || k.node.is_none() { let n = Rc::new(RefCell::new(Node::new("keyboard"))); s.borrow_mut().c = Content::Root(n.clone()); (k.s, k.node, k.w) = (Rc::downgrade(s), Some(n), 0.); }
        if (k.w, k.h, k.kind, k.es) != (w, h, Kind::of(a.u(1)), a.z(6)) || a.z(5) { k.es = a.z(6); k.begin(w, h, d, a.u(1)); }
        (k.action, k.dark) = (action, a.z(4));
        paint(vm);
        Ok(0)
    });
    n.n("auto", |vm, a| { let was = vm.ext.fw.soft.big(); vm.ext.fw.soft.auto(a.z(0)); if vm.ext.fw.soft.big() != was { paint(vm); } Ok(0) });
    n.n("touch", |vm, a| {
        let ms = vm.host.now() / 1_000_000;
        let k = &mut vm.ext.fw.soft;
        let look = |k: &Soft| (k.down.iter().map(|f| f.1).collect::<Vec<_>>(), k.page, k.shift, k.big(), k.more.clone());
        let was = look(k);
        let old = above_at(vm);
        let k = &mut vm.ext.fw.soft;
        let v = k.touch(a.i(0), a.i(1), a.f(2), a.f(3), ms);
        if look(k) != was {
            let new = above_at(vm);
            let s = &mut vm.ext.fw.screen;
            for r in old.iter().chain(&new) { s.damage = s.damage.union(r); }
            paint(vm);
        }
        Ok(vm.arr_ints(&v) as u64)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: u32 = 1; const MAIL: u32 = 0x21; const WEB: u32 = 0x11; const NUMBER: u32 = 2; const PHONE: u32 = 3; const DATE: u32 = 4;
    fn made(ty: u32) -> Soft { let mut s = Soft::default(); s.begin(1080., 672., 2.625, ty); s }
    fn mid(s: &Soft, k: Key) -> (f32, f32) { let r = s.keys.iter().find(|x| x.0 == k).unwrap_or_else(|| panic!("no {k:?}")).1; ((r.l + r.r) / 2., (r.t + r.b) / 2.) }
    fn tap(s: &mut Soft, k: Key, ms: u64) -> Vec<i32> { let (x, y) = mid(s, k); let mut v = s.touch(0, 0, x, y, ms); v.extend(s.touch(1, 0, x, y, ms + 50)); v }
    fn c(k: char) -> Vec<i32> { vec![k as i32] }
    #[test]
    fn each_place_has_one_key() {
        for ty in [TEXT, MAIL, WEB, NUMBER, PHONE, DATE] { for page in [Page::Letters, Page::Signs, Page::More] {
            let mut s = made(ty);
            if page != Page::Letters && ty < NUMBER || page == Page::Letters { if page != Page::Letters { tap(&mut s, Key::To(Page::Signs), 0); } if page == Page::More { tap(&mut s, Key::To(Page::More), 0); } } else { continue; }
            assert!(s.keys.len() >= 16);
            for y in 0..67 { for x in 0..108 {
                let (x, y) = (x as f32 * 10. + 0.5, y as f32 * 10. + 0.5);
                let n = s.keys.iter().filter(|(_, r)| r.l <= x && x < r.r && r.t <= y && y < r.b).count();
                // only beside the row that has a key less there is room
                assert!(n == 1 || n == 0 && s.keys.len() == 33 && (168. ..336.).contains(&y) && (x < 55. || x > 1025.), "{ty} {page:?}: {n} at {x} {y}");
            } }
            let all = s.keys.iter().fold(Rect::new(0., 0., 0., 0.), |a, k| a.union(&k.1));
            assert!((all.r - 1080.).abs() < 0.01 && (all.b - 672.).abs() < 0.01, "{all:?}");
        } }
    }
    #[test]
    fn everything_that_a_computer_has_can_be_written() {
        let mut all: Vec<char> = vec![];
        for p in [Page::Letters, Page::Signs, Page::More] { let mut s = made(TEXT); if p != Page::Letters { tap(&mut s, Key::To(Page::Signs), 0); } if p == Page::More { tap(&mut s, Key::To(Page::More), 0); } for (k, _) in &s.keys { if let Key::Char(c) = k { all.push(*c); all.push(c.to_ascii_uppercase()); } } }
        for c in ' '..='~' { assert!(all.contains(&c), "{c:?}"); }
        for ty in [MAIL, WEB, NUMBER, PHONE, DATE] { let s = made(ty); for k in [Key::Back, Key::Enter] { mid(&s, k); } }
        mid(&made(MAIL), Key::Char('@')); mid(&made(WEB), Key::Char('/')); mid(&made(NUMBER), Key::Char('-')); mid(&made(PHONE), Key::Char('+')); mid(&made(PHONE), Key::Char('#')); mid(&made(DATE), Key::Char(':')); mid(&made(DATE), Key::Char('/'));
        // a day begins with its number, a password for a page with a letter
        assert!(Kind::of(0x24) == Kind::Date && Kind::of(0xe1) == Kind::Text && Kind::of(0xd1) == Kind::Mail && Kind::of(0x2002) == Kind::Number && Kind::of(0) == Kind::Text);
    }
    #[test]
    fn capitals() {
        let (mut s, a) = (made(TEXT), Key::Char('a'));
        assert_eq!(tap(&mut s, a, 0), c('a'));
        // for one letter
        assert_eq!(tap(&mut s, Key::Shift, 1000), vec![]); assert!(s.big()); assert_eq!(tap(&mut s, a, 1100), c('A')); assert_eq!(tap(&mut s, a, 1200), c('a'));
        // taken back
        tap(&mut s, Key::Shift, 2000); tap(&mut s, Key::Shift, 3000); assert_eq!(tap(&mut s, a, 3100), c('a'));
        // for all of them
        tap(&mut s, Key::Shift, 4000); tap(&mut s, Key::Shift, 4200); assert_eq!([4300, 4400].map(|t| tap(&mut s, a, t)), [c('A'), c('A')]); s.auto(false); assert!(s.big()); tap(&mut s, Key::Shift, 5000); assert_eq!(tap(&mut s, a, 5100), c('a'));
        // the field wants one, and somebody does not
        s.auto(true); assert_eq!(tap(&mut s, a, 6000), c('A')); s.auto(true); tap(&mut s, Key::Shift, 7000); assert_eq!(tap(&mut s, a, 7100), c('a')); s.auto(true); assert_eq!(tap(&mut s, a, 7200), c('A'));
        s.auto(false); assert_eq!(tap(&mut s, a, 7300), c('a'));
        // what is no letter does not use it up
        tap(&mut s, Key::Shift, 8000); assert_eq!(tap(&mut s, Key::Char(','), 8100), c(',')); assert_eq!(tap(&mut s, a, 8200), c('A'));
    }
    #[test]
    fn signs_and_back() {
        let mut s = made(TEXT);
        assert_eq!(tap(&mut s, Key::To(Page::Signs), 0), vec![]); assert_eq!(tap(&mut s, Key::Char('7'), 100), c('7')); assert_eq!(tap(&mut s, Key::Char('('), 200), c('('));
        // a word begins after a space
        assert_eq!(tap(&mut s, Key::Char(' '), 300), c(' ')); assert_eq!(tap(&mut s, Key::Char('q'), 400), c('q'));
        assert_eq!((tap(&mut s, Key::Enter, 500), tap(&mut s, Key::Back, 600)), (vec![ENTER], vec![DEL]));
        // another field, another keyboard
        tap(&mut s, Key::To(Page::Signs), 700); s.begin(1080., 672., 2.625, NUMBER); assert_eq!(tap(&mut s, Key::Char('5'), 800), c('5')); s.begin(1080., 672., 2.625, TEXT); mid(&s, Key::Char('q'));
    }
    #[test]
    fn fingers() {
        let mut s = made(TEXT);
        let (q, w, a, del) = (mid(&s, Key::Char('q')), mid(&s, Key::Char('w')), mid(&s, Key::Char('a')), mid(&s, Key::Back));
        // between the edge and a key, and a little above all of them
        for (x, y) in [(1., a.1), (a.0, a.1)] { assert_eq!((s.touch(0, 0, x, y, 0), s.touch(1, 0, x, y, 9)), (vec![], c('a'))); }
        assert_eq!((s.touch(0, 0, q.0, -5., 0), s.touch(1, 0, q.0, -5., 9)), (vec![], c('q')));
        // it means the key that it leaves, and none when it has gone away
        s.touch(0, 0, q.0, q.1, 0); s.touch(2, 0, w.0, w.1, 5); assert_eq!(s.touch(1, 0, w.0, w.1, 9), c('w'));
        s.touch(0, 0, q.0, q.1, 0); s.touch(2, 0, q.0, -400., 5); assert_eq!(s.touch(1, 0, q.0, -400., 9), vec![]);
        s.touch(0, 0, q.0, q.1, 0); assert_eq!((s.touch(3, 0, q.0, q.1, 5), s.touch(1, 0, q.0, q.1, 9)), (vec![], vec![]));
        // who types fast has the next finger down before the last one is up
        assert_eq!([s.touch(0, 1, q.0, q.1, 0), s.touch(0, 2, w.0, w.1, 5), s.touch(1, 1, q.0, q.1, 9), s.touch(1, 2, w.0, w.1, 12)], [vec![], c('q'), vec![], c('w')]);
        // this one takes back at once, and goes on as long as it is held
        assert_eq!([s.touch(-1, 0, 0., 0., 0), s.touch(0, 0, del.0, del.1, 0), s.touch(-1, 0, 0., 0., 400), s.touch(2, 0, del.0 - 9., del.1, 410), s.touch(-1, 0, 0., 0., 450), s.touch(1, 0, del.0, del.1, 460), s.touch(-1, 0, 0., 0., 500)], [vec![], vec![DEL], vec![DEL], vec![], vec![DEL], vec![], vec![]]);
    }
    /// Down, held for a while, over the letters that come up to where `to` is, and up
    fn hold(s: &mut Soft, k: Key, to: f32) -> Vec<i32> { let (x, y) = mid(s, k); let mut v = s.touch(0, 0, x, y, 0); v.extend(s.touch(-1, 0, 0., 0., 500)); if to != 0. { v.extend(s.touch(2, 0, x + to * 108., y - 100., 600)); } v.extend(s.touch(1, 0, x + to * 108., y, 700)); v }
    #[test]
    fn letters_with_accents() {
        let mut s = made(TEXT);
        // the one that is wanted most is right above the finger, wherever the key is
        for (k, a) in [('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú'), ('n', 'ñ'), ('c', 'ç'), ('.', '?')] { assert_eq!(hold(&mut s, Key::Char(k), 0.), c(a), "{k}"); }
        assert_eq!([1., 2.].map(|n| hold(&mut s, Key::Char('a'), n)), [c('à'), c('â')]);
        assert_eq!((hold(&mut s, Key::Char('u'), -1.), hold(&mut s, Key::Char('u'), 1.)), (c('ù'), c('û')));
        // they can be large, and one of them uses up a capital as any letter does
        tap(&mut s, Key::Shift, 1000); assert_eq!(hold(&mut s, Key::Char('n'), 0.), c('Ñ')); assert_eq!(tap(&mut s, Key::Char('n'), 2000), c('n'));
        s.auto(true); assert_eq!((hold(&mut s, Key::Char('s'), 0.), hold(&mut s, Key::Char('a'), 0.)), (c('ß'), c('á')));
        // whoever lets go sooner means the key itself, and so does one that has no others
        assert_eq!((tap(&mut s, Key::Char('a'), 3000), hold(&mut s, Key::Char('w'), 0.)), (c('a'), c('w')));
        // all of them are on the keyboard, and each one can be reached
        for k in ('a'..='z').chain(['.']) {
            let n = others(k).chars().count() as i32;
            let (x, mut seen) = (mid(&s, Key::Char(k)).0, vec![]);
            for i in -9..=9 { let at = x + i as f32 * 108.; if (0. ..1080.).contains(&at) { let v = hold(&mut s, Key::Char(k), i as f32); if n > 0 { assert_eq!(v.len(), 1); if !seen.contains(&v[0]) { seen.push(v[0]); } } } }
            assert_eq!(seen.len() as i32, n, "{k}");
        }
        // none of them after all: the finger goes down and away from the keys above
        let (x, y) = mid(&s, Key::Char('e')); s.touch(0, 0, x, y, 0); s.touch(-1, 0, 0., 0., 500); s.touch(2, 0, x, y + 340., 600); assert_eq!(s.touch(1, 0, x, y + 340., 700), vec![]);
        // the next finger is there before this one is up
        let (a, b) = (mid(&s, Key::Char('a')), mid(&s, Key::Char('d'))); s.touch(0, 1, a.0, a.1, 0); s.touch(-1, 0, 0., 0., 500); assert_eq!([s.touch(0, 2, b.0, b.1, 600), s.touch(1, 1, a.0, a.1, 650), s.touch(1, 2, b.0, b.1, 700)], [c('á'), vec![], c('d')]);
        // signs have some, too; those keep to what they are, capital or not
        s.auto(true); tap(&mut s, Key::To(Page::Signs), 0); assert_eq!((hold(&mut s, Key::Char('?'), 0.), hold(&mut s, Key::Char('!'), 0.), hold(&mut s, Key::Char('$'), 0.)), (c('¿'), c('¡'), c('€')));
        tap(&mut s, Key::To(Page::More), 0); assert_eq!(tap(&mut s, Key::Char('π'), 0), c('π'));
    }
    #[test]
    fn spanish() {
        let mut s = Soft { es: true, ..Default::default() };
        s.begin(1080., 672., 2.625, TEXT);
        assert_eq!(tap(&mut s, Key::Char('ñ'), 0), c('ñ')); tap(&mut s, Key::Shift, 1000); assert_eq!(tap(&mut s, Key::Char('ñ'), 1100), c('Ñ'));
        // its row is as wide as the one above it, and nothing else has moved
        let (n, p) = (s.keys.iter().find(|k| k.0 == Key::Char('ñ')).unwrap().1, s.keys.iter().find(|k| k.0 == Key::Char('p')).unwrap().1);
        assert!((n.l - p.l).abs() < 0.01 && (n.r - p.r).abs() < 0.01 && n.t == p.b && s.keys.len() == 34);
        s.begin(1080., 672., 2.625, MAIL); mid(&s, Key::Char('ñ')); s.begin(1080., 672., 2.625, NUMBER); assert_eq!(s.keys.len(), made(NUMBER).keys.len());
        assert!(made(TEXT).keys.iter().all(|k| k.0 != Key::Char('ñ')));
    }
}
