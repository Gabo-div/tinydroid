//! H.264 the other way round, for whoever films the screen (adb/scrcpy.rs, adb/record.rs): windows and text that stand still, or move as a whole. Constrained baseline, which
//! every browser takes, without the filter between blocks. A picture takes about as many bytes as there is room for: if that is little it is coarse, and
//! whatever is coarse is sent again with the next ones until it is sharp.
use super::pixels::{add4, apart16, fetch_from, intra16, intra_chroma, Block, Out};
use super::tables::*;

/// Good enough to stay as it is, and the coarsest that is sent
const FINE: usize = 20;
const COARSE: usize = 40;
/// Of a macroblock: the decoder has something else there
const NEW: u8 = 255;
/// So many pixels at most something goes from one picture to the next, and so many ways there are for that
const FAR: i32 = 160;
const WAYS: usize = 3;
/// How much there is to say about a macroblock that is nothing like what was there before
const MUCH: usize = 17;
/// Good enough for what moves. It is sent again when it stands still.
const MOVING: usize = 32;
const BX: [usize; 16] = [0, 1, 0, 1, 2, 3, 2, 3, 0, 1, 0, 1, 2, 3, 2, 3];
const BY: [usize; 16] = [0, 0, 1, 1, 0, 0, 1, 1, 2, 2, 3, 3, 2, 2, 3, 3];

/// By the quantiser: what makes a coefficient small (the inverse of what the standard has for the way back), and what the decoder makes of it
struct Quant { mf: [i32; 16], v: [i32; 16], shift: u32, /* if 4x4 pixels, or 8x8 of a colour, are not further away from each other than this, nothing is left of the difference */ quiet: u32 }
static QUANT: [Quant; 52] = {
    const MF: [[i32; 3]; 6] = [[13107, 5243, 8066], [11916, 4660, 7490], [10082, 4194, 6554], [9362, 3647, 5825], [8192, 3355, 5243], [7282, 2893, 4559]];
    let mut t = [const { Quant { mf: [0; 16], v: [0; 16], shift: 0, quiet: 0 } }; 52];
    let mut q = 0;
    while q < 52 {
        let mut k = 0;
        while k < 16 { let w = [0, 2, 1][k % 2 + k / 4 % 2]; t[q].mf[k] = MF[q % 6][w]; t[q].v[k] = (V4[q % 6][w] as i32) << (q / 6); k += 1; }
        t[q].shift = 15 + q as u32 / 6;
        t[q].quiet = ((1 << t[q].shift) * 5 / 6 / (4 * MF[q % 6][1])) as u32;
        q += 1;
    }
    t
};
impl Quant {
    /// `round`: a part of the smallest step from which on it is one; `more`: the DC of a DC has been added up from more
    fn small(&self, c: i32, k: usize, round: i32, more: u32) -> i16 { let s = self.shift + more; let v = (c.abs() * self.mf[k] + (1 << s) / round) >> s; (if c < 0 { -v } else { v }) as i16 }
}
static TOKEN: [[(u16, u8); 62]; 4] = words(TOKEN_WORDS);
static ZERO: [[(u16, u8); 16]; 18] = words(ZERO_WORDS);
static RUN: [[(u16, u8); 15]; 7] = words(RUN_WORDS);

#[derive(Default)]
struct Pen { o: Vec<u8>, v: u64, n: u32 }
impl Pen {
    fn u(&mut self, n: u32, v: u32) { self.v = self.v << n | v as u64; self.n += n; while self.n >= 8 { self.n -= 8; self.o.push((self.v >> self.n) as u8); } }
    fn ue(&mut self, v: u32) { let n = (v + 1).ilog2(); self.u(n, 0); self.u(n + 1, v + 1); }
    fn se(&mut self, v: i32) { self.ue(if v > 0 { 2 * v as u32 - 1 } else { 2 * v.unsigned_abs() }); }
    fn word(&mut self, w: (u16, u8)) { self.u(w.1 as u32, w.0 as u32); }
    fn bits(&self) -> usize { self.o.len() * 8 + self.n as usize }
    /// A unit of the stream: whatever looks like the start of one inside of it gets a 3
    fn unit(mut self, kind: u8) -> Vec<u8> {
        self.u(1, 1);
        self.u((8 - self.n) % 8, 0);
        let mut v = Vec::with_capacity(self.o.len() * 65 / 64 + 8);
        v.extend([0, 0, 0, 1, kind]);
        let mut zeros = 0;
        for b in self.o { if zeros == 2 && b < 4 { v.push(3); zeros = 0; } v.push(b); zeros = if b == 0 { zeros + 1 } else { 0 }; }
        v
    }
    /// One block of coefficients in the order of the scan, `class` as in cavlc_block. Returns how many there are.
    fn block(&mut self, class: usize, c: &[i16]) -> u8 {
        let (mut lev, mut at, mut total) = ([0i32; 16], [0usize; 16], 0);
        for (i, v) in c.iter().enumerate().rev() { if *v != 0 { (lev[total], at[total]) = (*v as i32, i); total += 1; } }
        let ones = lev[..total.min(3)].iter().take_while(|v| v.abs() == 1).count();
        match TOKEN.get(class) { Some(t) => self.word(t[if total < 3 { total * (total + 1) / 2 } else { total * 4 - 6 } + ones]), None => self.u(6, if total == 0 { 3 } else { (total as u32 - 1) * 4 + ones as u32 }) }
        if total == 0 { return 0; }
        for v in &lev[..ones] { self.u(1, (*v < 0) as u32); }
        let mut sl = (total > 10 && ones < 3) as u32;
        for i in ones..total {
            let v = lev[i];
            let mut c = if v > 0 { 2 * v - 2 } else { -2 * v - 1 } as u32;
            if i == ones && ones < 3 { c -= 2; }
            if c < (if sl == 0 { 14 } else { 15 << sl }) { self.u((c >> sl) + 1, 1); self.u(sl, c & ((1 << sl) - 1)); }
            else if sl == 0 && c < 30 { self.u(15, 1); self.u(4, c - 14); }
            else { self.u(16, 1); self.u(12, c - if sl == 0 { 30 } else { 15 << sl }); }
            sl = sl.max(1);
            if v.abs() > 3 << (sl - 1) && sl < 6 { sl += 1; }
        }
        let mut zeros = at[0] + 1 - total;
        if total < c.len() { self.word(ZERO[total - 1 + if c.len() == 4 { 15 } else { 0 }][zeros]); }
        for i in 1..total { if zeros == 0 { break; } let r = at[i - 1] - at[i] - 1; self.word(RUN[zeros.min(7) - 1][r]); zeros -= r; }
        total as u8
    }
}

/// Brightness, and after it both colours at half the size, of 16x16 pixels. BT.709 with 16 to 235: what a decoder takes for granted if a video is not tiny
type Tile = [u8; 384];
fn tile(px: &[u32; 256]) -> Tile {
    let mut t = [0; 384];
    let (mut r, mut g, mut b) = ([0u16; 256], [0u16; 256], [0u16; 256]);
    for i in 0..256 { let (l, h) = (px[i] as u16, (px[i] >> 16) as u16); r[i] = l & 255; g[i] = l >> 8; b[i] = h & 255; }
    for i in 0..256 { t[i] = ((47 * r[i] + 157 * g[i] + 16 * b[i] + 128) >> 8) as u8 + 16; }
    for y in 0..8 {
        // the mean of two by two; all of it fits into 16 bits
        let mean = |c: &[u16; 256]| -> [i16; 8] {
            let c = &c[y * 32..][..32];
            let two: [u16; 16] = std::array::from_fn(|x| c[x] + c[x + 16]);
            std::array::from_fn(|x| ((two[x * 2] + two[x * 2 + 1] + 2) >> 2) as i16)
        };
        let (r, g, b) = (mean(&r), mean(&g), mean(&b));
        for x in 0..8 { t[256 + y * 8 + x] = (((112 * b[x] - 26 * r[x] - 86 * g[x] + 128) >> 8) + 128) as u8; }
        for x in 0..8 { t[320 + y * 8 + x] = (((112 * r[x] - 102 * g[x] - 10 * b[x] + 128) >> 8) + 128) as u8; }
    }
    t
}
/// How far N x N pixels are away from each other, all in all
fn apart<const N: usize>(t: &[u8], ts: usize, d: &[u8], st: usize) -> u32 { (0..N).map(|y| t[y * ts..][..N].iter().zip(&d[y * st..][..N]).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>()).sum() }
/// The difference of 4x4 pixels, transformed (add4 is the way back)
fn forward(s: &[u8], ss: usize, d: &[u8], st: usize) -> [i32; 16] {
    let mut c = [0i32; 16];
    for y in 0..4 { let (a, b) = (&s[y * ss..][..4], &d[y * st..][..4]); for x in 0..4 { c[y * 4 + x] = a[x] as i32 - b[x] as i32; } }
    for (each, next) in [(4, 1), (1, 4)] {
        for k in 0..4 {
            let i = |j: usize| k * each + j * next;
            let (s0, s1, d0, d1) = (c[i(0)] + c[i(3)], c[i(1)] + c[i(2)], c[i(0)] - c[i(3)], c[i(1)] - c[i(2)]);
            (c[i(0)], c[i(1)], c[i(2)], c[i(3)]) = (s0 + s1, 2 * d0 + d1, s0 - s1, d0 - 2 * d1);
        }
    }
    c
}
/// The DC of 16 blocks, and of four; both ways are the same
fn square(c: &mut [i32; 16]) {
    for (each, next) in [(4, 1), (1, 4)] {
        for k in 0..4 {
            let g = |j: usize| c[k * each + j * next];
            let (x, y, z, w) = (g(0) + g(1), g(0) - g(1), g(2) + g(3), g(2) - g(3));
            for (j, v) in [x + z, x - z, y - w, y + w].into_iter().enumerate() { c[k * each + j * next] = v; }
        }
    }
}
fn four(c: [i32; 4]) -> [i32; 4] { let [a, b, c, d] = c; [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d] }

type Planes = [Vec<u8>; 3];
pub struct Encoder {
    w: usize, h: usize, mw: usize, mh: usize,
    /// What the screen shows, what a decoder has of it, and what that had before if something has moved
    cur: Vec<Tile>, rec: Planes, old: Planes,
    /// Of each macroblock: how coarse the decoder has it
    q: Vec<u8>,
    /// Of the picture at hand: how many coefficients the blocks have, and vectors in quarters of a pixel
    nz: Vec<[u8; 24]>, mv: Vec<Option<[i16; 2]>>,
    way: (i32, i32), num: u32, turn: bool,
}
impl Encoder {
    pub fn new(w: usize, h: usize) -> Encoder {
        let (mw, mh) = (w.div_ceil(16), h.div_ceil(16));
        let n = mw * mh;
        Encoder { w, h, mw, mh, cur: vec![tile(&[0; 256]); n], rec: [vec![0; n * 256], vec![0; n * 64], vec![0; n * 64]], old: Default::default(), q: vec![NEW; n], nz: vec![[0; 24]; n], mv: vec![None; n], way: (0, 0), num: 0, turn: false }
    }
    /// What a decoder has to know before a picture that needs none before it
    pub fn head(&self) -> Vec<u8> {
        let n = self.mw * self.mh;
        let mut p = Pen::default();
        // baseline that keeps to the rules of others, too; the level is the first one that has so many macroblocks 60 times a second
        let level = [(1800, 31), (3600, 32), (4096, 40), (8704, 42), (9830, 50), (16384, 51)].iter().find(|l| n <= l.0).map_or(52, |l| l.1);
        for v in [66, 0xe0, level] { p.u(8, v); }
        // numbers of 8 bits for pictures that are shown as they come, and need the one before
        for v in [0, 4, 2, 1] { p.ue(v); }
        p.u(1, 0);
        p.ue(self.mw as u32 - 1);
        p.ue(self.mh as u32 - 1);
        p.u(2, 3);
        let (r, b) = ((self.mw * 16 - self.w) / 2, (self.mh * 16 - self.h) / 2);
        p.u(1, (r + b > 0) as u32);
        if r + b > 0 { for v in [0, r, 0, b] { p.ue(v as u32); } }
        // what the colours mean, and that nothing has to wait for a later picture
        p.u(3, 0b100);
        p.u(1, 1);
        p.u(3, 5);
        p.u(2, 0b01);
        for _ in 0..3 { p.u(8, 1); }
        p.u(5, 0);
        p.u(2, 0b11);
        for v in [0, 0, 11, 11, 0, 1] { p.ue(v); }
        let mut v = p.unit(0x67);
        let mut p = Pen::default();
        p.ue(0);
        p.ue(0);
        p.u(2, 0);
        for _ in 0..3 { p.ue(0); }
        p.u(3, 0);
        for _ in 0..3 { p.se(0); }
        p.u(3, 0b100);
        v.extend(p.unit(0x68));
        v
    }
    /// New pixels of a part: its corner is that of a macroblock, and it ends with one or with the picture. Red comes first.
    pub fn put(&mut self, x: usize, y: usize, w: usize, h: usize, px: &[u8], stride: usize) {
        for ty in (0..h).step_by(16) {
            for tx in (0..w).step_by(16) {
                let mut p = [0u32; 256];
                let n = (w - tx).min(16);
                for (k, l) in p.chunks_exact_mut(16).enumerate() {
                    let s = &px[(ty + k).min(h - 1) * stride + tx * 4..][..n * 4];
                    for (a, b) in l.iter_mut().zip(s.chunks_exact(4)) { *a = u32::from_le_bytes(b.try_into().unwrap()); }
                    let v = l[n - 1];
                    l[n..].fill(v);
                }
                let (t, m) = (tile(&p), (y + ty) / 16 * self.mw + (x + tx) / 16);
                if t != self.cur[m] { self.cur[m] = t; self.q[m] = NEW; }
            }
        }
    }
    /// Most of what is new was there before, so many pixels away. It need not be true.
    pub fn moved(&mut self, x: i32, y: i32) { self.way = (self.way.0 + x, self.way.1 + y); }
    /// Would another picture be better than the last one?
    pub fn rough(&self) -> bool { self.q.iter().any(|q| *q as usize > FINE) }
    /// The next picture. `key`: it needs none before it. `room`: about so many bytes; if there is not much to say it takes less.
    pub fn next(&mut self, key: bool, room: usize) -> Vec<u8> {
        if key { self.q.fill(NEW); self.turn = !self.turn; self.num = 0; } else { self.num = (self.num + 1) & 255; }
        let way = std::mem::take(&mut self.way);
        let way = (way != (0, 0) && way.0.abs().max(way.1.abs()) < 512).then_some([way.0 as i16 * -4, way.1 as i16 * -4]);
        let ways = if key { vec![] } else { self.ways(way) };
        if ways.is_empty() { self.old = Default::default(); } else { for (o, r) in self.old.iter_mut().zip(&self.rec) { o.clone_from(r); } }
        let from = if key { vec![] } else { self.origins(&ways) };
        let much = |m: usize| if key { MUCH } else { 1 + from[m].1.min(4096) as usize / 256 };
        let changed = (0..self.q.len()).filter(|m| self.q[*m] == NEW).map(much).sum::<usize>();
        let bits = room * 8;
        let first = match bits * MUCH / changed.max(1) { 0..=79 => 36, 80..=159 => 32, 160..=319 => 28, 320..=639 => 24, _ => FINE };
        let mut p = Pen::default();
        p.ue(0);
        p.ue(if key { 7 } else { 5 });
        p.ue(0);
        p.u(8, self.num);
        if key { p.ue(self.turn as u32); p.u(2, 0); } else { p.u(3, 0); }
        p.se(first as i32 - 26);
        p.ue(1);
        // `said`: the quantiser that the decoder knows of. `spare`: what may go into that which is there already, but coarse
        let (mut qp, mut said, mut skip, mut done, mut spare) = (first, first, 0, 0, bits.saturating_sub(changed * 200 / MUCH).max(bits / 8) as isize);
        for m in 0..self.q.len() {
            let (new, was) = (self.q[m] == NEW, p.bits());
            if new {
                let (used, fair) = (was + spare.min(0).unsigned_abs(), bits * done / changed);
                if used > fair + bits / 16 { qp = (qp + 1).min(COARSE); } else if used + bits / 16 < fair { qp = (qp - 1).max(first); }
                done += much(m);
                let q = if from.get(m).is_some_and(|f| f.0 != [0, 0]) { qp.max(MOVING) } else { qp };
                self.one(&mut p, m, q, &mut said, &mut skip, key, from.get(m).copied());
            } else if self.q[m] as usize > FINE && spare > 0 {
                self.one(&mut p, m, FINE, &mut said, &mut skip, key, None);
                spare -= (p.bits() - was) as isize;
            } else { self.still(&mut p, m, [0, 0], &mut skip); }
        }
        if skip > 0 { p.ue(skip); }
        p.unit(if key { 0x65 } else { 0x41 })
    }
    /// What a macroblock looked like that has come this way (in quarters of a pixel), and how far that is from what it is like now
    fn came(&self, m: usize, v: [i16; 2], to: &mut Block) -> u32 {
        let (st, x, y) = (self.mw * 16, (m % self.mw * 16) as i32, (m / self.mw * 16) as i32);
        fetch_from(&mut Out { d: to, o: 0, st: 16 }, &self.rec[0], st, (st, self.mh * 16), true, x, y, v, 16, 16);
        apart16(&self.cur[m], 16, to, 16, u32::MAX)
    }
    /// Which ways has what is new come? Some macroblocks that are easy to recognize look for themselves in the picture before, up and down and to both sides. Where several of them
    /// have come from is worth a look for all the others. `hint`: somebody says that it is this way
    fn ways(&self, hint: Option<[i16; 2]>) -> Vec<[i16; 2]> {
        let (st, high) = (self.mw * 16, self.mh as i32 * 16);
        let new: Vec<usize> = (0..self.q.len()).filter(|m| self.q[*m] == NEW).collect();
        let place = |m: usize| ((m % self.mw * 16) as i32, (m / self.mw * 16) as i32);
        let easy = |m: usize| {
            let t = &self.cur[m];
            let step = |by: usize| t[..256 - by].iter().zip(&t[by..256]).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>();
            step(1) > 512 && step(16) > 512
        };
        let mut found: Vec<((i32, i32), Vec<usize>)> = vec![];
        for m in new.iter().copied().step_by((new.len() / 128).max(1)).filter(|m| easy(*m)).take(32) {
            let (x, y) = place(m);
            let old = |dx: i32, dy: i32, most: u32| {
                let (x, y) = (x + dx, y + dy);
                if x < 0 || y < 0 || x + 16 > st as i32 || y + 16 > high { return most; }
                apart16(&self.cur[m], 16, &self.rec[0][y as usize * st + x as usize..], st, most)
            };
            // (it need not be the same pixels: half of one makes a difference)
            let mut best = (old(0, 0, u32::MAX) / 2, (0, 0));
            for d in 1..=FAR { for v in [(d, 0), (-d, 0), (0, d), (0, -d)] { let c = old(v.0, v.1, best.0); if c < best.0 { best = (c, v); } } }
            while best.1 != (0, 0) {
                let at = best.1;
                for v in [(1, 0), (-1, 0), (0, 1), (0, -1)] { let c = old(at.0 + v.0, at.1 + v.1, best.0); if c < best.0 { best = (c, (at.0 + v.0, at.1 + v.1)); } }
                if best.1 == at { break; }
            }
            if best.1 == (0, 0) { continue; }
            match found.iter_mut().find(|f| (f.0.0 - best.1.0).abs().max((f.0.1 - best.1.1).abs()) < 2) { Some(f) => f.1.push(m), None => found.push((best.1, vec![m])) }
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.1.len()));
        let mut t = [0; 256];
        let mut all: Vec<[i16; 2]> = hint.into_iter().collect();
        for (v, who) in found.into_iter().take_while(|f| f.1.len() > 1).take(WAYS) {
            let mut v = [v.0 as i16 * 4, v.1 as i16 * 4];
            for k in [0, 1] {
                if v[k] == 0 { continue; }
                let mut far = |q: i16| { let mut v = v; v[k] += q; who.iter().take(6).map(|m| self.came(*m, v, &mut t)).sum::<u32>() };
                v[k] += (-5..=5).min_by_key(|q| (far(*q), q.abs())).unwrap();
            }
            if !all.contains(&v) { all.push(v); }
        }
        all
    }
    /// Where each of the new macroblocks comes from: its own place, or the way that it has come, and how much else it is now
    fn origins(&self, ways: &[[i16; 2]]) -> Vec<([i16; 2], u32)> {
        let st = self.mw * 16;
        let mut l = vec![([0i16; 2], 0u32); self.q.len()];
        let mut t = [0; 256];
        for m in 0..self.q.len() {
            if self.q[m] != NEW { continue; }
            // what is near has mostly come from the same place, and then there is nothing to say about it
            let near = [if m % self.mw > 0 { l[m - 1].0 } else { [0; 2] }, if m >= self.mw { l[m - self.mw].0 } else { [0; 2] }];
            let mut best = ([0; 2], u32::MAX);
            for v in near.iter().chain([&[0; 2]]).chain(ways) {
                if best.1 < 128 { break; }
                if *v == best.0 && best.1 != u32::MAX { continue; }
                let c = if *v == [0; 2] { let o = (m / self.mw * st + m % self.mw) * 16; apart16(&self.cur[m], 16, &self.rec[0][o..], st, best.1) } else { self.came(m, *v, &mut t) } + if near.contains(v) { 4 } else { 64 };
                if c < best.1 { best = (*v, c); }
            }
            l[m] = best;
        }
        l
    }
    /// The vector that is expected here (8.4.1.3), and the one of a macroblock without a word (8.4.1.1)
    fn expected(&self, m: usize) -> ([i16; 2], [i16; 2]) {
        let (x, mw) = (m % self.mw, self.mw);
        let (a, b) = ((x > 0).then(|| self.mv[m - 1]), (m >= mw).then(|| self.mv[m - mw]));
        let c = if m < mw { None } else if x + 1 < mw { Some(self.mv[m - mw + 1]) } else if x > 0 { Some(self.mv[m - mw - 1]) } else { None };
        let l = [a, b, c].map(|v| v.flatten());
        let v = if m < mw { l[0].unwrap_or([0, 0]) } else {
            let mut there = l.iter().flatten();
            match (there.next(), there.next()) {
                (Some(v), None) => *v,
                _ => { let [a, b, c] = l.map(|v| v.unwrap_or([0, 0])); [0, 1].map(|i| a[i].max(b[i]).min(a[i].min(b[i]).max(c[i]))) }
            }
        };
        let still = |v: Option<Option<[i16; 2]>>| v.is_none() || v == Some(Some([0, 0]));
        (v, if still(a) || still(b) { [0, 0] } else { v })
    }
    /// Nothing but where it comes from. That has to be there already.
    fn still(&mut self, p: &mut Pen, m: usize, v: [i16; 2], skip: &mut u32) {
        let (near, silent) = self.expected(m);
        (self.mv[m], self.nz[m]) = (Some(v), [0; 24]);
        if v == silent { *skip += 1; return; }
        p.ue(std::mem::take(skip));
        p.ue(0);
        for i in 0..2 { p.se((v[i] - near[i]) as i32); }
        p.ue(0);
    }
    /// Which table is for this block: how many coefficients those to the left and above have
    fn class(&self, m: usize, b: usize) -> usize {
        let (from, n) = if b < 16 { (0, 4) } else { (b & !3, 2) };
        let l = if (b - from) % n > 0 { Some(self.nz[m][b - 1]) } else if m % self.mw > 0 { Some(self.nz[m - 1][b + n - 1]) } else { None };
        let t = if b - from >= n { Some(self.nz[m][b - n]) } else if m >= self.mw { Some(self.nz[m - self.mw][b + n * (n - 1)]) } else { None };
        match match (l, t) { (Some(l), Some(t)) => (l + t + 1) >> 1, (l, t) => l.or(t).unwrap_or(0) } { 0 | 1 => 0, 2 | 3 => 1, 4..=7 => 2, _ => 4 }
    }
    /// A macroblock that has something to say
    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, p: &mut Pen, m: usize, qp: usize, said: &mut usize, skip: &mut u32, key: bool, from: Option<([i16; 2], u32)>) {
        let (x, y, st, sc) = (m % self.mw, m / self.mw, self.mw * 16, self.mw * 8);
        let (o, oc, left, above) = ((y * st + x) * 16, (y * sc + x) * 8, x > 0, y > 0);
        let (t, new) = (self.cur[m], self.q[m] == NEW);
        let dear = 1u32 << (qp / 6) >> 2;
        self.q[m] = qp as u8;
        let (from, mut cost) = if key { ([0, 0], u32::MAX) } else { from.unwrap_or(([0, 0], 0)) };
        let mut mode = None;
        // (on the average two steps of brightness away from each other)
        if key || new && cost > 512 {
            let mut keep = [0u8; 256];
            for (k, l) in keep.chunks_exact_mut(16).enumerate() { l.copy_from_slice(&self.rec[0][o + k * st..][..16]); }
            for (k, ok) in [(2, true), (0, above), (1, left), (3, above && left)] {
                if !ok { continue; }
                intra16(&mut self.rec[0], o, st, k, left, above);
                let c = apart::<16>(&t, 16, &self.rec[0][o..], st) + dear * 24;
                if c < cost { (mode, cost) = (Some(k), c); }
            }
            match mode { Some(k) => intra16(&mut self.rec[0], o, st, k, left, above), None => for (k, l) in keep.chunks_exact(16).enumerate() { self.rec[0][o + k * st..][..16].copy_from_slice(l); } }
        }
        let round = if mode.is_some() { 3 } else { 6 };
        let mut shade = 0;
        if mode.is_some() {
            let mut best = u32::MAX;
            for (k, ok) in [(0, true), (1, left), (2, above), (3, above && left), (255, true)] {
                if !ok { continue; }
                for i in 1..3 { intra_chroma(&mut self.rec[i], oc, sc, if k == 255 { shade } else { k }, left, above); }
                let c = if k == 255 { u32::MAX } else { (0..2).map(|i| apart::<8>(&t[256 + i * 64..], 8, &self.rec[i + 1][oc..], sc)).sum() };
                if c < best { (best, shade) = (c, k); }
            }
        } else if from != [0, 0] {
            for i in 0..3 {
                let k = if i == 0 { 1 } else { 2 };
                let (n, st) = (16 / k, st / k);
                fetch_from(&mut Out { d: &mut self.rec[i], o: if i == 0 { o } else { oc }, st }, &self.old[i], st, (st, self.mh * n), i == 0, (x * n) as i32, (y * n) as i32, from, n, n);
            }
        }
        // brightness
        let q = &QUANT[qp];
        let (mut lev, mut dc, mut set) = ([[0i16; 16]; 24], [0i32; 16], 0u32);
        for k in 0..16 {
            let (bx, by) = (BX[k], BY[k]);
            let (a, b) = (&t[by * 64 + bx * 4..], &self.rec[0][o + by * 4 * st + bx * 4..]);
            if mode.is_none() && apart::<4>(a, 16, b, st) <= q.quiet { continue; }
            let c = forward(a, 16, b, st);
            dc[by * 4 + bx] = c[0];
            let mut any = 0;
            for i in mode.is_some() as usize..16 { let z = ZZ4[i] as usize; let v = q.small(c[z], z, round, 0); lev[k][i] = v; any |= v; }
            if any != 0 { set |= 1 << (k / 4); }
        }
        if mode.is_some() {
            if set != 0 { set = 15; }
            square(&mut dc);
            for v in &mut dc { *v = q.small(*v >> 1, 0, round, 1) as i32; }
        }
        let mean: [i16; 16] = std::array::from_fn(|i| dc[ZZ4[i] as usize] as i16);
        if mode.is_some() { square(&mut dc); }
        for k in 0..16 {
            let (bx, by) = (BX[k], BY[k]);
            let mut c = [0i32; 16];
            if set >> (k / 4) & 1 != 0 { for i in 0..16 { let z = ZZ4[i] as usize; c[z] = lev[k][i] as i32 * q.v[z]; } }
            if mode.is_some() { c[0] = (dc[by * 4 + bx] * q.v[0] + 2) >> 2; }
            if c != [0; 16] { add4(&mut self.rec[0], o + by * 4 * st + bx * 4, st, &mut c); }
        }
        // colours
        let q = &QUANT[QPC[qp] as usize];
        let (mut hue, mut deep) = ([[0i16; 4]; 2], 0u32);
        for i in 0..2 {
            if mode.is_none() && apart::<8>(&t[256 + i * 64..], 8, &self.rec[i + 1][oc..], sc) <= q.quiet { continue; }
            let mut dc = [0; 4];
            for k in 0..4 {
                let (bx, by) = (k & 1, k >> 1);
                let c = forward(&t[256 + i * 64 + by * 32 + bx * 4..], 8, &self.rec[i + 1][oc + by * 4 * sc + bx * 4..], sc);
                dc[k] = c[0];
                for j in 1..16 { let z = ZZ4[j] as usize; let v = q.small(c[z], z, round, 0); lev[16 + i * 4 + k][j] = v; if v != 0 { deep = 2; } }
            }
            hue[i] = four(dc).map(|v| q.small(v, 0, round, 1));
            if hue[i] != [0; 4] { deep = deep.max(1); }
        }
        if deep > 0 {
            for i in 0..2 {
                if deep == 1 && hue[i] == [0; 4] { continue; }
                let dc = four(hue[i].map(|v| v as i32));
                for k in 0..4 {
                    let mut c = [0i32; 16];
                    if deep == 2 { for j in 1..16 { let z = ZZ4[j] as usize; c[z] = lev[16 + i * 4 + k][j] as i32 * q.v[z]; } }
                    c[0] = (dc[k] * q.v[0]) >> 1;
                    if c != [0; 16] { add4(&mut self.rec[i + 1], oc + (k >> 1) * 4 * sc + (k & 1) * 4, sc, &mut c); }
                }
            }
        }
        // and what the stream has of all that
        let parts = set | deep << 4;
        if let Some(k) = mode {
            if !key { p.ue(std::mem::take(skip)); }
            p.ue(1 + k as u32 + 4 * deep + if set != 0 { 12 } else { 0 } + if key { 0 } else { 5 });
            p.ue(shade as u32);
            (self.mv[m], self.nz[m]) = (None, [0; 24]);
        } else if parts == 0 { return self.still(p, m, from, skip); } else {
            let near = self.expected(m).0;
            p.ue(std::mem::take(skip));
            p.ue(0);
            for i in 0..2 { p.se((from[i] - near[i]) as i32); }
            p.ue(CBP_P.iter().position(|c| *c as u32 == parts).unwrap() as u32);
            (self.mv[m], self.nz[m]) = (Some(from), [0; 24]);
        }
        p.se(qp as i32 - std::mem::replace(said, qp) as i32);
        if mode.is_some() { p.block(self.class(m, 0), &mean); }
        for k in 0..16 { if set >> (k / 4) & 1 != 0 { let b = BY[k] * 4 + BX[k]; self.nz[m][b] = p.block(self.class(m, b), &lev[k][mode.is_some() as usize..]); } }
        if deep > 0 { for h in &hue { p.block(3, h); } }
        if deep == 2 { for b in 16..24 { self.nz[m][b] = p.block(self.class(m, b), &lev[b][1..]); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::Decoder;
    /// Numbers that look like any others, the same ones every time
    struct Dice(u32);
    impl Dice { fn to(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as usize % n } }
    /// A screen, and somebody who films it
    struct Set { w: usize, h: usize, px: Vec<u32>, e: Encoder, stream: Vec<Vec<u8>>, had: Vec<[Vec<u8>; 3]> }
    impl Set {
        fn new(w: usize, h: usize) -> Set { let mut s = Set { w, h, px: vec![0xffff_ffff; w * h], e: Encoder::new(w, h), stream: vec![], had: vec![] }; s.show(0, 0, w, h); s }
        fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: u32) { for l in self.px.chunks_mut(self.w).skip(y).take(h) { let e = l.len().min(x + w); if x < e { l[x..e].fill(c); } } }
        /// Letters, as far as a codec sees it: thin dark strokes on something plain
        fn text(&mut self, d: &mut Dice, x: usize, y: usize, w: usize, h: usize) {
            for ty in (y..y + h).step_by(20) { let mut tx = x; while tx < x + w { for _ in 0..3 { let (a, b, long) = (d.to(9), d.to(14), d.to(12)); if d.to(2) == 0 { self.fill(tx + a, ty + 2, 2, long, 0xff20_2020); } else { self.fill(tx, ty + b, a, 2, 0xff40_3020); } } tx += 12; } }
        }
        fn show(&mut self, x: usize, y: usize, w: usize, h: usize) {
            let (l, t) = (x & !15, y & !15);
            let (r, b) = ((x + w).next_multiple_of(16).min(self.w), (y + h).next_multiple_of(16).min(self.h));
            let bytes: Vec<u8> = self.px.iter().flat_map(|p| p.to_le_bytes()).collect();
            if l < r && t < b { self.e.put(l, t, r - l, b - t, &bytes[(t * self.w + l) * 4..], self.w * 4); }
        }
        fn shoot(&mut self, key: bool, room: usize) -> usize {
            let mut a = if key { self.e.head() } else { vec![] };
            a.extend(self.e.next(key, room));
            self.had.push(self.e.rec.clone());
            self.stream.push(a);
            self.stream.last().unwrap().len()
        }
        /// Until there is nothing left to improve
        fn settle(&mut self) -> usize { let mut n = 0; while self.e.rough() { self.shoot(false, 8000); n += 1; assert!(n < 400, "it never ends"); } n }
        /// Whoever watches has exactly what the encoder thinks that he has.
        fn seen(&self) -> Vec<(usize, usize)> {
            let mut d = Decoder::new();
            for (i, a) in self.stream.iter().enumerate() { d.push(a, i as i64); }
            d.drain();
            let mut all = vec![];
            while let Some(f) = d.frame() {
                f.look();
                let n = all.len();
                for (p, had) in self.had[n].iter().enumerate() {
                    let (o, st) = f.plane(p);
                    let mine = if p == 0 { self.e.mw * 16 } else { self.e.mw * 8 };
                    for (y, l) in had.chunks(mine).enumerate() { if f.px[o + y * st..][..mine] != *l { panic!("picture {n}, plane {p}, line {y}"); } }
                }
                all.push(f.seen());
            }
            assert_eq!((d.bad(), all.len()), (0, self.stream.len()));
            all
        }
        /// How far the brightness is from what is on the screen, in dB
        fn like(&self) -> f64 {
            let mut e = 0.;
            for y in 0..self.h { for x in 0..self.w { let p = self.px[y * self.w + x]; let c = |s: u32| (p >> s & 255) as f64; let l = 16. + (0.2126 * c(0) + 0.7152 * c(8) + 0.0722 * c(16)) * 219. / 255.; e += (l - self.e.rec[0][y * self.e.mw * 16 + x] as f64).powi(2); } }
            10. * (255. * 255. / (e / (self.w * self.h) as f64).max(1e-9)).log10()
        }
    }
    /// A decoder goes by the level: it has to be one that has pictures of this size 60 times a second. (Of the standard, table A-1: so many macroblocks at most in a second, and in a picture)
    #[test]
    fn what_a_decoder_has_to_do() {
        const MOST: [(u8, usize, usize); 7] = [(31, 108_000, 3600), (32, 216_000, 5120), (40, 245_760, 8192), (42, 522_240, 8704), (50, 589_824, 22_080), (51, 983_040, 36_864), (52, 2_073_600, 36_864)];
        for (w, h) in [(360usize, 640usize), (576, 1280), (720, 1280), (768, 1344), (720, 1600), (1080, 1920), (1200, 1920), (1440, 2560), (1440, 3200), (2160, 3840)] {
            let n = w.div_ceil(16) * h.div_ceil(16);
            assert_eq!(Encoder::new(w, h).head()[7], MOST.iter().find(|m| n * 60 <= m.1 && n <= m.2).unwrap().0, "{w} x {h}");
        }
    }
    /// Every size, also one that ends within a macroblock, and it gets as good as it looks
    #[test]
    fn a_screen_with_text() {
        for (w, h) in [(16, 16), (100, 70), (176, 144), (270, 480)] {
            let mut s = Set::new(w, h);
            let mut d = Dice(7);
            s.fill(0, 0, w, 24, 0xffb0_4030);
            s.text(&mut d, 4, 30, w * 3 / 4, h / 2);
            s.show(0, 0, w, h);
            s.shoot(true, 4000);
            s.settle();
            assert!(s.like() > 40., "{w}x{h}: {} dB", s.like());
            let all = s.seen();
            assert!(all.iter().all(|a| *a == (w, h)), "{w}x{h}: {:?}", all[0]);
        }
    }
    /// Colours come back as they were: a decoder takes them for BT.709, not for all of 0 to 255
    #[test]
    fn colours() {
        for c in [0xff00_0000u32, 0xffff_ffff, 0xff00_00ff, 0xff00_ff00, 0xffff_0000, 0xff80_c040] {
            let mut s = Set::new(32, 32);
            s.fill(0, 0, 32, 32, c);
            s.show(0, 0, 32, 32);
            s.shoot(true, 4000);
            s.settle();
            let mut d = Decoder::new();
            for a in &s.stream { d.push(a, 0); }
            d.drain();
            let f = std::iter::from_fn(|| d.frame()).last().unwrap();
            assert!(f.bt709 && !f.full);
            f.look();
            let v = |p: usize| f.px[f.plane(p).0 + 5] as f64 - if p == 0 { 16. } else { 128. };
            let (y, u, v) = (v(0) * 255. / 219., v(1) * 255. / 224., v(2) * 255. / 224.);
            let back = [y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u];
            for (i, b) in back.iter().enumerate() { let want = (c >> (8 * i) & 255) as f64; assert!((b - want).abs() < 6., "{c:x}: {back:?}"); }
        }
    }
    /// What stands still costs next to nothing, and a list that moves is not sent again.
    #[test]
    fn stillness_and_scrolling() {
        let mut s = Set::new(270, 480);
        let mut d = Dice(3);
        s.text(&mut d, 4, 0, 260, 480);
        s.show(0, 0, 270, 480);
        let whole = s.shoot(true, 60_000);
        s.settle();
        assert!(s.shoot(false, 8000) < 24);
        for by in [7usize, 16, 33] {
            let from = s.px.clone();
            for y in 0..480 - by { let (a, b) = (y * 270, (y + by) * 270); s.px[a..a + 270].copy_from_slice(&from[b..b + 270]); }
            s.fill(0, 480 - by, 270, by, 0xffff_ffff);
            s.text(&mut d, 4, 480 - by, 260, by.max(20));
            s.show(0, 0, 270, 480);
            s.e.moved(0, -(by as i32));
            let n = s.shoot(false, 60_000);
            assert!(n * 5 < whole, "{by}: {n} of {whole} bytes");
        }
        s.settle();
        assert!(s.like() > 40.);
        s.seen();
    }
    /// One page goes over another one, which goes away more slowly and gets darker: nobody says how far, and it is no whole number of pixels either. That is not sent again.
    #[test]
    fn a_page_that_comes_in() {
        let (w, h) = (270, 480);
        let mut d = Dice(5);
        let mut page = |c: u32| { let mut s = Set::new(w, h); s.fill(0, 0, w, h, c); s.fill(0, 0, w, 40, c ^ 0x20_4060); s.text(&mut d, 8, 8, w - 24, h - 40); s.px };
        let (a, b) = (page(0xffff_ffff), page(0xffe0_f0ff));
        // (between two pixels a point has something of both)
        let at = |p: &[u32], x: f32, y: usize| { let x = x.clamp(0., w as f32 - 1.001); let (i, k) = (x as usize, x.fract()); let c = |s: u32| { let v = |i: usize| (p[y * w + i] >> s & 255) as f32; (v(i) * (1. - k) + v(i + 1) * k + 0.5) as u32 }; c(0) | c(8) << 8 | c(16) << 16 | 0xff00_0000 };
        let mut s = Set::new(w, h);
        s.px.clone_from(&a);
        s.show(0, 0, w, h);
        let whole = s.shoot(true, 60_000);
        s.settle();
        // it is there already, but for the last steps: what is new on the way is another matter
        let show = |s: &mut Set, left: f32| {
            for y in 0..h { for x in 0..w { let x_ = x as f32; s.px[y * w + x] = if x_ >= left { at(&b, x_ - left, y) } else { at(&a, x_ + (w as f32 - left) * 0.25, y) }; } }
            s.show(0, 0, w, h);
        };
        show(&mut s, 150.);
        s.shoot(false, 60_000);
        s.settle();
        let mut sent = 0;
        for k in 1..=10 { show(&mut s, 150. - k as f32 * 8.25); sent += s.shoot(false, 60_000); assert!(s.like() > 30., "{k}: {} dB", s.like()); }
        assert!(sent < whole * 3 / 2, "ten pictures have {sent} bytes, the whole page {whole}");
        s.settle();
        assert!(s.like() > 40.);
        s.seen();
    }
    /// A picture that is hard to press together keeps to its room as well as it can, and gets sharp later.
    #[test]
    fn little_room() {
        let mut s = Set::new(270, 480);
        let mut d = Dice(9);
        for p in &mut s.px { *p = 0xff00_0000 | d.to(1 << 24) as u32; }
        s.show(0, 0, 270, 480);
        let n = s.shoot(true, 30_000);
        assert!(n < 60_000, "{n} bytes");
        let coarse = s.like();
        assert!(s.settle() > 0);
        assert!(s.like() > coarse + 5.);
        s.seen();
    }
    /// Anything at any time
    #[test]
    fn whatever_happens() {
        for seed in 1..=6 {
            let (w, h) = [(144, 112), (90, 162), (48, 200)][seed % 3];
            let mut s = Set::new(w, h);
            let mut d = Dice(seed as u32 * 7919);
            s.shoot(true, 3000);
            for _ in 0..60 {
                let (x, y) = (d.to(w), d.to(h));
                let (a, b) = (1 + d.to(w - x), 1 + d.to(h - y));
                match d.to(6) {
                    0 => { let c = 0xff00_0000 | d.to(1 << 24) as u32; s.fill(x, y, a, b, c); s.show(x, y, a, b); }
                    1 => { s.text(&mut d, x, y, a, b); s.show(0, 0, w, h); }
                    2 => { for _ in 0..a * b / 4 { let (i, j) = (d.to(a), d.to(b)); s.px[(y + j) * w + x + i] = 0xff00_0000 | d.to(1 << 24) as u32; } s.show(x, y, a, b); }
                    3 | 4 => {
                        let (mx, my) = (d.to(41) as i32 - 20, d.to(61) as i32 - 30);
                        let from = s.px.clone();
                        for j in 0..h as i32 { for i in 0..w as i32 { let (fx, fy) = (i - mx, j - my); if fx >= 0 && fy >= 0 && fx < w as i32 && fy < h as i32 { s.px[(j * w as i32 + i) as usize] = from[(fy * w as i32 + fx) as usize]; } } }
                        s.show(0, 0, w, h);
                        // (a hint may also be wrong)
                        if d.to(5) == 0 { s.e.moved(my, mx); } else { s.e.moved(mx, my); }
                    }
                    _ => {}
                }
                let key = d.to(12) == 0;
                let room = 200 + d.to(6000);
                s.shoot(key, room);
            }
            s.settle();
            assert!(s.like() > 38., "{seed}: {} dB", s.like());
            s.seen();
        }
    }
}
