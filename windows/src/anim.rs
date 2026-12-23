//! Springs like the ones in Compose, and lists whose rows glide.
use std::{collections::HashMap, sync::Arc};

/// Damping ratio and stiffness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring(pub f32, pub f32);
pub const PRESS: Spring = Spring(0.45, 400.0);
pub const ART: Spring = Spring(0.55, 200.0);
pub const SLIDE: Spring = Spring(0.85, 300.0);
pub const POP: Spring = Spring(0.5, 400.0);
pub const SLOW: Spring = Spring(0.7, 350.0);
pub const FAST: Spring = Spring(0.7, 600.0);
pub const MOVE: Spring = Spring(0.8, 400.0);
pub const LINE: Spring = Spring(0.55, 220.0);

impl Spring {
    pub fn seconds(self) -> f32 { 400f32.ln() / (self.0 * self.1.sqrt()) }
    /// How far the way from 0 to 1 is done; overshoots like a real spring.
    pub fn at(self, t: f32) -> f32 {
        if t <= 0.0 { return 0.0 }
        if t >= self.seconds() { return 1.0 }
        let (w, z) = (self.1.sqrt(), self.0);
        let d = w * (1.0 - z * z).sqrt();
        1.0 - (-z * w * t).exp() * ((d * t).cos() + z * w / d * (d * t).sin())
    }
}

/// A value that follows its goal and keeps its speed when the goal changes halfway.
#[derive(Clone, Copy)]
pub struct Follow { pub v: f32, speed: f32, pub goal: f32, near: f32, pub at: f64 }
impl Follow {
    pub fn new(v: f32, now: f64) -> Follow { Follow { v, speed: 0.0, goal: v, near: 0.0005, at: now } }
    /// Returns whether it is still moving.
    pub fn step(&mut self, goal: f32, s: Spring, now: f64) -> bool {
        if goal != self.goal { self.goal = goal; self.near = ((goal - self.v).abs() * 0.002).max(0.0005) }
        let t = ((now - self.at) as f32).clamp(0.0, 0.1);
        self.at = now;
        let (x, w, z) = (self.v - goal, s.1.sqrt(), s.0);
        let d = w * (1.0 - z * z).sqrt();
        let (fade, b) = ((-z * w * t).exp(), (self.speed + z * w * x) / d);
        let (sin, cos) = (d * t).sin_cos();
        let x2 = fade * (x * cos + b * sin);
        self.speed = fade * ((b * d - z * w * x) * cos - (x * d + z * w * b) * sin);
        self.v = goal + x2;
        if x2.abs() < self.near && self.speed.abs() < self.near * 20.0 { self.v = goal; self.speed = 0.0; return false }
        true
    }
}

pub fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn glide(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); if t < 0.5 { 4.0 * t.powi(3) } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 } }
pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

/// A scrolled area. The wheel moves the goal and the position eases after it.
#[derive(Default)]
pub struct Scroll { pub pos: f32, pub goal: f32, pub max: f32, run: Option<(f32, f32, f64, f32)>, at: f64 }
impl Scroll {
    pub fn by(&mut self, d: f32) { self.run = None; self.goal = (self.goal + d).clamp(0.0, self.max) }
    pub fn jump(&mut self, to: f32) { self.run = None; self.pos = to; self.goal = to }
    pub fn glide(&mut self, to: f32, seconds: f32, now: f64) { self.run = Some((self.pos, to, now, seconds)); self.goal = to }
    pub fn step(&mut self, max: f32, now: f64, calm: bool) -> bool {
        self.max = max.max(0.0);
        let dt = ((now - self.at) as f32).clamp(0.0, 0.1);
        self.at = now;
        self.goal = self.goal.clamp(0.0, self.max);
        if calm { self.run = None; self.pos = self.goal }
        if let Some((from, to, start, seconds)) = self.run {
            let (t, to) = ((now - start) as f32 / seconds, to.clamp(0.0, self.max));
            self.pos = mix(from, to, glide(t));
            if t >= 1.0 { self.run = None; self.goal = to }
            return self.run.is_some()
        }
        self.pos += (self.goal - self.pos) * (1.0 - (-dt * 20.0).exp());
        if (self.goal - self.pos).abs() < 0.3 { self.pos = self.goal; return false }
        true
    }
}

/// Rows that stay glide to their new place, new ones fade in and old ones fade out.
/// A new scene starts over with a cascade.
pub struct Row<T> { key: (Arc<str>, u32), pub item: T, pub y: f32, born: f64, cascade: bool, shift: f32, moved: f64 }
pub struct Rows<T> { scene: Option<String>, pub all: Vec<Row<T>>, pub leaving: Vec<(T, f32, f64)>, pub height: f32 }
/// Where and how a row is drawn right now.
#[derive(Clone, Copy)]
pub struct Pose { pub y: f32, pub scale: f32, pub alpha: f32, pub busy: bool }

impl<T: Clone> Rows<T> {
    pub fn new(height: f32) -> Self { Rows { scene: None, all: vec![], leaving: vec![], height } }
    pub fn sync(&mut self, items: impl Iterator<Item = (Arc<str>, T)>, scene: &str, now: f64) {
        let fresh = self.scene.as_deref() != Some(scene);
        let mut old: HashMap<(Arc<str>, u32), Row<T>> = HashMap::new();
        if fresh { self.leaving.clear(); self.all.clear(); self.scene = Some(scene.into()) }
        for row in self.all.drain(..) { old.insert(row.key.clone(), row); }
        let mut seen: HashMap<Arc<str>, u32> = HashMap::new();
        for (i, (id, item)) in items.enumerate() {
            let n = seen.entry(id.clone()).or_insert(0);
            *n += 1;
            let (key, y) = ((id, *n), i as f32 * self.height);
            self.all.push(match old.remove(&key) {
                Some(mut row) => {
                    if row.y != y { row.shift = row.pose(now, false).y - y; row.moved = now; row.y = y }
                    row.item = item;
                    row
                }
                None => Row { key, item, y, born: if !fresh { now + 0.06 } else if i <= 16 { now + i as f64 * 0.028 } else { 0.0 },
                    cascade: fresh, shift: 0.0, moved: 0.0 }
            });
        }
        for (_, row) in old { let y = row.pose(now, false).y; self.leaving.push((row.item, y, now)) }
    }
    /// Lets a row glide to its place from where it is now.
    pub fn settle(&mut self, i: usize, y: f32, now: f64) { if let Some(r) = self.all.get_mut(i) { r.shift = y - r.y; r.moved = now } }
    pub fn total(&self) -> f32 { self.all.len() as f32 * self.height }
    pub fn gone(&mut self, now: f64) { self.leaving.retain(|l| now - l.2 < 0.18) }
}
impl<T> Row<T> {
    pub fn pose(&self, now: f64, calm: bool) -> Pose {
        let (mut p, born) = (Pose { y: self.y, scale: 1.0, alpha: 1.0, busy: false }, (now - self.born) as f32);
        if born < SLIDE.seconds() {
            let t = SLIDE.at(born);
            p.busy = true;
            p.alpha = t.clamp(0.0, 1.0);
            if !calm {
                p.scale = mix(if self.cascade { 0.97 } else { 0.9 }, 1.0, t);
                if self.cascade { p.y += 22.0 * (1.0 - t) }
            }
        }
        let moved = (now - self.moved) as f32;
        if self.shift != 0.0 && !calm && moved < MOVE.seconds() { p.y += self.shift * (1.0 - MOVE.at(moved)); p.busy = true }
        p
    }
}
/// A row on its way out.
pub fn leaving(at: f64, now: f64) -> Pose {
    let t = ((now - at) as f32 / 0.18).clamp(0.0, 1.0);
    let t = 1.0 - (1.0 - t).powi(2);
    Pose { y: 0.0, scale: mix(1.0, 0.94, t), alpha: 1.0 - t, busy: true }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn springs_arrive() {
        for s in [PRESS, ART, SLIDE, POP, SLOW, FAST, MOVE, LINE] {
            assert!((s.at(s.seconds() * 0.999) - 1.0).abs() < 0.01);
            let mut f = Follow::new(0.0, 0.0);
            let steps = (1..600).take_while(|i| f.step(100.0, s, *i as f64 / 60.0)).count();
            assert!(steps < 120 && f.v == 100.0, "{s:?} took {steps}");
        }
    }
    #[test]
    fn follow_matches_the_curve() {
        let mut f = Follow::new(0.0, 0.0);
        for i in 1..=12 { f.step(1.0, SLIDE, i as f64 / 60.0); }
        assert!((f.v - SLIDE.at(0.2)).abs() < 0.01);
    }
    #[test]
    fn rows_glide_and_leave() {
        let row = |s: &str| (Arc::from(s), s.to_string());
        let mut rows = Rows::new(70.0);
        rows.sync(["a", "b", "c"].into_iter().map(row), "x", 1.0);
        assert!(rows.all[2].pose(1.0, false).alpha == 0.0 && rows.all[2].pose(5.0, false).alpha == 1.0);
        rows.sync(["b", "c", "b"].into_iter().map(row), "x", 5.0);
        assert_eq!((rows.leaving.len(), rows.all[0].pose(5.0, false).y, rows.all[0].pose(9.0, false).y), (1, 70.0, 0.0));
        rows.settle(1, 100.0, 9.0);
        assert_eq!((rows.all[1].pose(9.0, false).y, rows.all[1].pose(12.0, false).y), (100.0, 70.0));
        rows.gone(5.2);
        assert!(rows.leaving.is_empty());
        rows.sync(["z"].into_iter().map(row), "y", 6.0);
        assert!(rows.leaving.is_empty() && rows.all.len() == 1);
    }
    #[test]
    fn scrolling_stays_inside() {
        let mut s = Scroll::default();
        s.step(100.0, 0.0, false); s.by(500.0);
        for i in 1..200 { s.step(100.0, i as f64 / 60.0, false); }
        assert_eq!(s.pos, 100.0);
        s.step(40.0, 4.0, false); s.step(40.0, 9.0, true);
        assert_eq!(s.pos, 40.0);
    }
}
