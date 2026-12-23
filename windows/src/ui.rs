//! What every screen is built from: text, colours, clickable regions, typed text and small widgets.
use crate::{anim::*, app::Act, glass};
use skia_safe::{font::Edging, textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle}, BlendMode, Canvas, Color4f, Contains, FontMgr,
    FontStyle, Paint, Path, Point, RRect, Rect, TextBlob, TextBlobBuilder};
use std::{collections::HashMap, hash::{Hash, Hasher}, rc::Rc};

pub const ICE: Color4f = rgb(0x9BD8FF);
pub const INK: Color4f = rgb(0x070A14);
/// The black of glass bars.
pub const COAL: Color4f = rgb(0x0A0A0B);
pub const PINK: Color4f = rgb(0xFF4D74);
pub const DIM: Color4f = white(0.7);
pub const WHITE: Color4f = white(1.0);
pub const fn rgb(c: u32) -> Color4f {
    Color4f::new((c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0)
}
pub const fn white(a: f32) -> Color4f { Color4f::new(1.0, 1.0, 1.0, a) }
pub const fn black(a: f32) -> Color4f { Color4f::new(0.0, 0.0, 0.0, a) }
/// Mixes two colours the way CSS does, weighing them by how solid they are.
pub fn blend(a: Color4f, b: Color4f, t: f32) -> Color4f {
    let alpha = mix(a.a, b.a, t);
    if alpha <= 0.0 { return Color4f::new(0.0, 0.0, 0.0, 0.0) }
    let part = |x: f32, y: f32| mix(x * a.a, y * b.a, t) / alpha;
    Color4f::new(part(a.r, b.r), part(a.g, b.g), part(a.b, b.b), alpha)
}
pub fn fill(c: Color4f) -> Paint { let mut p = Paint::new(c, None); p.set_anti_alias(true); p }
pub fn at(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect::from_xywh(x, y, w, h) }
pub fn round(r: Rect, radius: f32) -> RRect { let m = radius.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0); RRect::new_rect_xy(r, m, m) }
pub fn id(name: &str, n: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (name, n).hash(&mut h);
    h.finish()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Type { size: u32, weight: i32, spacing: i32, kind: u8 }
pub const fn font(size: f32, weight: i32) -> Type { Type { size: (size * 10.0) as u32, weight, spacing: 0, kind: 0 } }
impl Type {
    pub const fn spaced(mut self, by: f32) -> Type { self.spacing = (by * 10.0) as i32; self }
    pub const fn black(mut self) -> Type { self.kind = 1; self }
    /// Digits of equal width, so running times do not wobble.
    pub const fn digits(mut self) -> Type { self.kind = 2; self }
    pub const fn symbols(mut self) -> Type { self.kind = 3; self }
    pub fn px(self) -> f32 { self.size as f32 / 10.0 }
}

pub struct Text { blob: Option<TextBlob>, pub w: f32, pub h: f32 }
impl Text {
    pub fn draw(&self, c: &Canvas, x: f32, y: f32, color: Color4f) { self.paint(c, x, y, &fill(color)) }
    pub fn paint(&self, c: &Canvas, x: f32, y: f32, paint: &Paint) { if let Some(b) = &self.blob { c.draw_text_blob(b, (x, y), paint); } }
}

pub struct Hit { pub rect: Rect, pub id: u64, pub act: Act, pub tip: &'static str, pub wall: bool }

/// A line of typed text with a selection.
#[derive(Default)]
pub struct Field { pub text: String, pub caret: usize, pub anchor: usize, pub shift: f32, pub blink: f64, pub ime: String }
impl Field {
    pub fn set(&mut self, text: &str) { self.text = text.into(); self.caret = text.len(); self.anchor = self.caret; self.ime.clear() }
    pub fn range(&self) -> std::ops::Range<usize> { self.caret.min(self.anchor)..self.caret.max(self.anchor) }
    pub fn insert(&mut self, new: &str) {
        let new: String = new.chars().filter(|c| !c.is_control()).collect();
        let r = self.range();
        self.text.replace_range(r.clone(), &new);
        self.caret = r.start + new.len(); self.anchor = self.caret;
    }
    /// The next stop left or right of the caret, a letter or a word away.
    pub fn stop(&self, right: bool, word: bool) -> usize {
        let mut i = self.caret;
        let mut met = false;
        loop {
            let next = if right { self.text[i..].chars().next() } else { self.text[..i].chars().next_back() };
            let Some(ch) = next else { return i };
            if word && met && ch.is_whitespace() != right { if !right || !ch.is_whitespace() { return i } }
            if word && right && met && ch.is_whitespace() { met = true }
            met |= if right { ch.is_whitespace() } else { !ch.is_whitespace() };
            if right { i += ch.len_utf8() } else { i -= ch.len_utf8() }
            if !word { return i }
        }
    }
    pub fn go(&mut self, to: usize, select: bool) { self.caret = to; if !select { self.anchor = to } }
    pub fn erase(&mut self, right: bool, word: bool) {
        if self.range().is_empty() { self.anchor = self.stop(right, word) }
        self.insert("");
    }
}

enum Motion { Follow(Follow), Fade { from: f32, to: f32, start: f64, long: f32, seen: f64 } }

pub struct Ui {
    pub now: f64, pub calm: bool, pub busy: bool, pub wake: f64, pub mouse: Point, pub inside: bool,
    pub hits: Vec<Hit>, pub hot: Vec<u64>, pub down: u64, pub focus: u64, pub ring: bool, pub clip: Rect, pub scale: f32,
    pub areas: Vec<(Rect, crate::app::Area)>, pub tip_since: f64, pub window_w: f32, pub drawn: u32, #[cfg(feature = "driver")] pub trace: bool, pub origin: Point,
    motions: HashMap<u64, Motion>, texts: HashMap<u64, (Rc<Text>, f64)>, fonts: FontCollection, manager: FontMgr, icons: Vec<Path>, swept: f64,
    pub glass: glass::Glass,
}

const FAMILIES: [&[&str]; 4] = [&["Segoe UI Variable Text", "Segoe UI", "Segoe UI Emoji"], &["Segoe UI Black", "Segoe UI", "Segoe UI Emoji"],
    &["Segoe UI Variable Text", "Segoe UI"], &["Segoe Fluent Icons", "Segoe MDL2 Assets"]];

impl Ui {
    pub fn new() -> Ui {
        let manager = FontMgr::new();
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(manager.clone(), None);
        Ui { now: 0.0, calm: false, busy: false, wake: f64::MAX, mouse: Point::new(-1.0, -1.0), inside: false, hits: vec![], hot: vec![], down: 0,
            focus: 0, ring: false, clip: Rect::default(), scale: 1.0, areas: vec![], tip_since: 0.0, window_w: 0.0, drawn: 0, #[cfg(feature = "driver")] trace: false, origin: Point::default(), motions: HashMap::new(),
            texts: HashMap::new(), fonts, manager, swept: 0.0, glass: glass::Glass::new(),
            icons: ICONS.iter().map(|d| Path::from_svg(d).expect("icon")).collect() }
    }
    pub fn begin(&mut self, now: f64, w: f32, h: f32) {
        self.now = now; self.window_w = w; self.drawn += 1; self.busy = false; self.wake = f64::MAX; self.clip = at(0.0, 0.0, w, h); self.origin = Point::default();
        self.hits.clear(); self.areas.clear();
        if now - self.swept > 5.0 {
            self.swept = now;
            self.motions.retain(|_, m| now - match m { Motion::Follow(f) => f.at, Motion::Fade { seen, .. } => *seen } < 4.0);
            self.texts.retain(|_, t| now - t.1 < 8.0);
            self.fonts.paragraph_cache_mut().reset();
        }
    }
    /// Asks for another frame after some seconds.
    #[cfg_attr(feature = "driver", track_caller)]
    pub fn later(&mut self, seconds: f64) {
        #[cfg(feature = "driver")] if self.trace && seconds < 0.15 { println!("later {seconds:.3} {}", std::panic::Location::caller()) }
        // Moments that lie close together share a frame
        let at = self.now + seconds;
        self.wake = self.wake.min(if seconds > 0.06 { (at * 10.0).ceil() / 10.0 } else { at })
    }

    // ---- Motion ----
    pub fn spring(&mut self, id: u64, goal: f32, s: Spring) -> f32 {
        let (now, calm) = (self.now, self.calm);
        let m = self.motions.entry(id).or_insert_with(|| Motion::Follow(Follow::new(goal, now)));
        let Motion::Follow(f) = m else { return goal };
        if calm { *f = Follow::new(goal, now); return goal }
        if f.step(goal, s, now) { self.busy = true }
        f.v
    }
    pub fn fade(&mut self, id: u64, goal: f32, long: f32) -> f32 { self.fade_from(id, goal, goal, long) }
    /// Fades to the goal; a value that is new starts at `first`.
    pub fn fade_from(&mut self, id: u64, first: f32, goal: f32, long: f32) -> f32 {
        let now = self.now;
        let m = self.motions.entry(id).or_insert(Motion::Fade { from: first, to: first, start: now - 100.0, long, seen: now });
        let Motion::Fade { from, to, start, long, seen } = m else { return goal };
        let value = |from: f32, to: f32, start: f64, long: f32| mix(from, to, smooth(((now - start) as f32 / long).min(1.0)));
        if *to != goal { *from = value(*from, *to, *start, *long); *to = goal; *start = now }
        *seen = now;
        if now - *start < *long as f64 { self.busy = true }
        value(*from, *to, *start, *long)
    }
    /// Where a one time spring that began at `start` is now.
    pub fn run(&mut self, start: f64, s: Spring) -> f32 {
        let t = (self.now - start) as f32;
        if t >= s.seconds() || self.calm { return 1.0 }
        self.busy = true;
        s.at(t)
    }
    #[cfg(feature = "driver")] pub fn motions(&self) -> usize { self.motions.len() + self.texts.len() }
    pub fn forget(&mut self, id: u64) { self.motions.remove(&id); }

    // ---- Text ----
    pub fn measure(&self, f: Type) -> (f32, f32) {
        let style = FontStyle::new(f.weight.into(), skia_safe::font_style::Width::NORMAL, skia_safe::font_style::Slant::Upright);
        let face = FAMILIES[f.kind as usize].iter().find_map(|n| self.manager.match_family_style(n, style));
        let m = skia_safe::Font::new(face.unwrap_or_else(|| self.manager.legacy_make_typeface(None, style).expect("a font")), f.px()).metrics().1;
        ((-m.ascent).round(), m.descent.round())
    }
    pub fn text(&mut self, s: &str, f: Type) -> Rc<Text> { self.lines(s, f, f32::MAX, 1, 0.0) }
    /// One line that ends in dots when there is no room.
    pub fn cut(&mut self, s: &str, f: Type, width: f32) -> Rc<Text> { self.lines(s, f, width, 1, 0.0) }
    pub fn lines(&mut self, s: &str, f: Type, width: f32, most: usize, tall: f32) -> Rc<Text> {
        let width = if width > 9000.0 { 9000.0 } else { width.max(1.0).ceil() };
        let key = id(s, (f, width as u32, most, tall as u32));
        if let Some(t) = self.texts.get_mut(&key) { t.1 = self.now; return t.0.clone() }
        let (up, below) = self.measure(f);
        let tall = if tall > 0.0 { tall } else { up + below };
        let mut style = TextStyle::new();
        style.set_font_families(FAMILIES[f.kind as usize]).set_font_size(f.px()).set_letter_spacing(f.spacing as f32 / 10.0).set_subpixel(true)
            .set_font_edging(Edging::AntiAlias).set_font_hinting(skia_safe::FontHinting::None)
            .set_font_style(FontStyle::new(f.weight.into(), skia_safe::font_style::Width::NORMAL, skia_safe::font_style::Slant::Upright));
        if f.kind == 2 { style.add_font_feature("tnum", 1) }
        let mut form = ParagraphStyle::new();
        form.set_text_style(&style).set_max_lines(most);
        if width < 9000.0 { form.set_ellipsis("…"); }
        let mut b = ParagraphBuilder::new(&form, &self.fonts);
        b.add_text(s);
        let mut p = b.build();
        p.layout(width);
        let (mut blob, mut rows) = (TextBlobBuilder::new(), 1);
        p.visit(|line, info| if let Some(i) = info {
            rows = rows.max(line + 1);
            if i.count() == 0 { return }
            let y = line as f32 * tall + (tall - up - below) / 2.0 + up;
            let (glyphs, places) = blob.alloc_run_pos(i.font(), i.count(), None);
            glyphs.copy_from_slice(i.glyphs());
            for (to, from) in places.iter_mut().zip(i.positions()) { *to = Point::new(from.x + i.origin().x, from.y + y) }
        });
        let text = Rc::new(Text { blob: blob.make(), w: p.longest_line(), h: rows as f32 * tall });
        self.texts.insert(key, (text.clone(), self.now));
        text
    }
    pub fn width(&mut self, s: &str, f: Type) -> f32 {
        if s.is_empty() { return 0.0 }
        // Spaces at the end do not count for a paragraph, so a dot stands behind them
        if s.ends_with(' ') { return self.text(&format!("{s}."), f).w - self.text(".", f).w }
        self.text(s, f).w
    }

    // ---- Regions ----
    pub fn hit(&mut self, rect: Rect, id: u64, act: Act, tip: &'static str) {
        let mut r = rect.with_offset(self.origin);
        if r.intersect(self.clip) { self.hits.push(Hit { rect: r, id, act, tip, wall: false }) }
    }
    /// Keeps the mouse from reaching what lies below.
    pub fn wall(&mut self, rect: Rect) {
        self.hits.push(Hit { rect: rect.with_offset(self.origin), id: 0, act: Act::None, tip: "", wall: true })
    }
    pub fn find_hot(&mut self) -> bool {
        let mut hot = vec![];
        if self.inside { for h in self.hits.iter().rev() {
            if h.rect.contains(self.mouse) { if h.wall { break } hot.push(h.id) }
        } }
        let changed = hot != self.hot;
        if changed { self.tip_since = self.now }
        self.hot = hot;
        changed
    }
    pub fn over(&self, id: u64) -> bool { self.hot.contains(&id) && (self.down == 0 || self.hot.contains(&self.down)) }
    pub fn held(&self, id: u64) -> bool { self.down == id && self.hot.contains(&id) }
    pub fn focused(&self, id: u64) -> bool { self.ring && self.focus == id }
    pub fn outline(&self, c: &Canvas, id: u64, r: Rect, radius: f32) {
        if !self.focused(id) { return }
        let mut p = fill(ICE);
        p.set_style(skia_safe::PaintStyle::Stroke).set_stroke_width(2.0);
        c.draw_rrect(round(r.with_outset((2.0, 2.0)), radius + 2.0), &p);
    }
    /// How much a button is pressed in, as a scale.
    pub fn press(&mut self, i: u64, to: f32) -> f32 { let goal = if self.held(i) { to } else { 1.0 }; self.spring(id("press", i), goal, PRESS) }
    pub fn hover(&mut self, i: u64) -> f32 { let goal = self.over(i) as u8 as f32; self.fade(id("hover", i), goal, 0.25) }

    // ---- Widgets ----
    pub fn pill_width(&mut self, label: &str) -> f32 { self.text(label, font(14.0, 600)).w + 32.0 }
    pub fn pill(&mut self, c: &Canvas, r: Rect, label: &str, on: bool, act: Act) {
        let i = id("pill", format!("{act:?}")); // the label may change while it is pressed
        let lit = self.fade(id("lit", i), on as u8 as f32, 0.25);
        let (over, s) = (self.hover(i), self.press(i, 0.92));
        let color = blend(blend(white(0.14), white(0.24), over), blend(ICE, rgb(0xC3E8FF), over), lit);
        scaled(c, s, r.center(), || {
            c.draw_rrect(round(r, 99.0), &fill(color));
            let t = self.cut(label, font(14.0, 600), r.width() - 20.0);
            t.draw(c, r.left + (r.width() - t.w) / 2.0, r.top + (r.height() - t.h) / 2.0, blend(WHITE, INK, lit));
        });
        self.outline(c, i, r, 99.0);
        self.hit(r, i, act, "");
    }
    pub fn icon(&self, c: &Canvas, icon: Icon, x: f32, y: f32, size: f32, color: Color4f) {
        let n = c.save();
        c.translate((x - size / 2.0, y - size / 2.0)).scale((size / 24.0, size / 24.0));
        c.draw_path(&self.icons[icon as usize], &fill(color));
        c.restore_to_count(n);
    }
    /// A round button around (x, y); colours are for rest and under the mouse.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, c: &Canvas, i: u64, icon: Icon, x: f32, y: f32, d: f32, size: f32, colors: (Color4f, Color4f), act: Act, tip: &'static str) {
        let (over, s) = (self.hover(i), self.press(i, 0.92));
        scaled(c, s, Point::new(x, y), || {
            if over > 0.0 { c.draw_circle((x, y), d / 2.0, &fill(white(0.12 * over))); }
            self.icon(c, icon, x, y, size, blend(colors.0, colors.1, over));
        });
        let r = at(x - d / 2.0, y - d / 2.0, d, d);
        self.outline(c, i, r, d / 2.0);
        self.hit(r, i, act, tip);
    }
    pub fn field(&mut self, c: &Canvas, f: &mut Field, i: u64, r: Rect, t: Type, hint: &str) {
        let on = self.focus == i;
        let shown = if f.ime.is_empty() { f.text.clone() } else { let mut s = f.text.clone(); s.insert_str(f.caret, &f.ime); s };
        let caret = self.width(&shown[..f.caret + f.ime.len()], t);
        let total = self.width(&shown, t);
        f.shift = f.shift.min(caret).max(caret - r.width() + 2.0).clamp(0.0, (total - r.width() + 2.0).max(0.0));
        let line = self.measure(t);
        let y = r.top + (r.height() - line.0 - line.1) / 2.0;
        let n = c.save();
        c.clip_rect(r.with_outset((1.0, 0.0)), None, true);
        let x = r.left - f.shift;
        if on && !f.range().is_empty() {
            let (a, b) = (self.width(&f.text[..f.range().start], t), self.width(&f.text[..f.range().end], t));
            c.draw_rect(at(x + a, y, b - a, line.0 + line.1), &fill(Color4f::new(ICE.r, ICE.g, ICE.b, 0.35)));
        }
        if shown.is_empty() { self.cut(hint, t, r.width()).draw(c, x, y, DIM) } else { self.text(&shown, t).draw(c, x, y, WHITE) }
        if !f.ime.is_empty() { let a = self.width(&f.text[..f.caret], t); c.draw_rect(at(x + a, y + line.0 + 2.0, caret - a, 1.0), &fill(ICE)); }
        if on {
            let beat = (self.now - f.blink).rem_euclid(1.0);
            if beat < 0.5 { c.draw_rect(at(x + caret, y, 1.5, line.0 + line.1), &fill(ICE)); }
            self.later(if beat < 0.5 { 0.5 - beat } else { 1.0 - beat });
        }
        c.restore_to_count(n);
    }
    /// Which letter lies at this distance from the start of the field.
    pub fn letter(&mut self, text: &str, t: Type, x: f32) -> usize {
        let mut best = (x.abs(), 0);
        for (i, ch) in text.char_indices() {
            let end = i + ch.len_utf8();
            let off = (self.width(&text[..end], t) - x).abs();
            if off < best.0 { best = (off, end) }
        }
        best.1
    }
}

pub fn scaled(c: &Canvas, s: f32, around: Point, draw: impl FnOnce()) {
    if s == 1.0 { return draw() }
    let n = c.save();
    c.translate(around).scale((s, s)).translate(-around);
    draw();
    c.restore_to_count(n);
}
/// Draws as one see-through picture.
pub fn faded(c: &Canvas, bounds: Rect, alpha: f32, draw: impl FnOnce()) {
    if alpha <= 0.0 { return }
    if alpha >= 1.0 { return draw() }
    let n = c.save_layer_alpha_f(bounds, alpha);
    draw();
    c.restore_to_count(n);
}
/// Lets a drawing fade out along the stops (position from top in pixels, how solid).
pub fn masked(c: &Canvas, r: Rect, stops: &[(f32, f32)], draw: impl FnOnce()) {
    let n = c.save();
    c.clip_rect(r, None, true);
    c.save_layer(&skia_safe::canvas::SaveLayerRec::default().bounds(&r));
    draw();
    let mut p = Paint::default();
    p.set_blend_mode(BlendMode::DstIn).set_shader(glass::down(r, stops.iter().map(|s| (s.0 / r.height(), black(s.1)))));
    c.draw_rect(r, &p);
    c.restore_to_count(n);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon { Play, Pause, Next, Prev, Close, Heart, More, Shuffle, Repeat, Down, Home, Clock, Volume, Plus, Gear, Moon, Lines, Trash, Sliders, Pencil, Get, Compass, Left, Right }
const ICONS: [&str; 24] = ["M8,5v14l11,-7z", "M6,19h4V5H6zM14,5v14h4V5z", "M6,18l8.5,-6L6,6zM16,6v12h2V6z", "M6,6h2v12H6zM9.5,12l8.5,6V6z",
    "M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z",
    "M12,21.35l-1.45,-1.32C5.4,15.36 2,12.28 2,8.5 2,5.42 4.42,3 7.5,3c1.74,0 3.41,0.81 4.5,2.09C13.09,3.81 14.76,3 16.5,3 19.58,3 22,5.42 22,8.5c0,3.78 -3.4,6.86 -8.55,11.54z",
    "M3,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M10,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M17,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0",
    "M10.59,9.17L5.41,4 4,5.41l5.17,5.17zM14.5,4l2.04,2.04L4,18.59 5.41,20 17.96,7.46 20,9.5V4zM14.83,13.41l-1.41,1.41 3.13,3.13L14.5,20H20v-5.5l-2.04,2.04z",
    "M7,7h10v3l4,-4 -4,-4v3H5v6h2zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2z", "M7.41,8.59L12,13.17l4.59,-4.58L18,10l-6,6 -6,-6z",
    "M10,20v-6h4v6h5v-8h3L12,3 2,12h3v8z",
    "M13,3a9,9 0,0 0,-9 9H1l3.89,3.89 0.07,0.14L9,12H6a7,7 0,1 1,2.05 4.95l-1.41,1.41A9,9 0,1 0,13 3zM12,8v5l4.28,2.54 0.72,-1.21 -3.5,-2.08V8z",
    "M3,9v6h4l5,5V4L7,9zM16.5,12c0,-1.77 -1.02,-3.29 -2.5,-4.03v8.05c1.48,-0.73 2.5,-2.25 2.5,-4.02z",
    "M19,13h-6v6h-2v-6H5v-2h6V5h2v6h6z",
    "M19.14,12.94c0.04,-0.3 0.06,-0.61 0.06,-0.94c0,-0.32 -0.02,-0.64 -0.07,-0.94l2.03,-1.58c0.18,-0.14 0.23,-0.41 0.12,-0.61l-1.92,-3.32c-0.12,-0.22 -0.37,-0.29 -0.59,-0.22l-2.39,0.96c-0.5,-0.38 -1.03,-0.7 -1.62,-0.94L14.4,2.81c-0.04,-0.24 -0.24,-0.41 -0.48,-0.41h-3.84c-0.24,0 -0.43,0.17 -0.47,0.41L9.25,5.35C8.66,5.59 8.12,5.92 7.63,6.29L5.24,5.33c-0.22,-0.08 -0.47,0 -0.59,0.22L2.74,8.87C2.62,9.08 2.66,9.34 2.86,9.48l2.03,1.58C4.84,11.36 4.8,11.69 4.8,12s0.02,0.64 0.07,0.94l-2.03,1.58c-0.18,0.14 -0.23,0.41 -0.12,0.61l1.92,3.32c0.12,0.22 0.37,0.29 0.59,0.22l2.39,-0.96c0.5,0.38 1.03,0.7 1.62,0.94l0.36,2.54c0.05,0.24 0.24,0.41 0.48,0.41h3.84c0.24,0 0.44,-0.17 0.47,-0.41l0.36,-2.54c0.59,-0.24 1.13,-0.56 1.62,-0.94l2.39,0.96c0.22,0.08 0.47,0 0.59,-0.22l1.92,-3.32c0.12,-0.22 0.07,-0.47 -0.12,-0.61L19.14,12.94zM12,15.6c-1.98,0 -3.6,-1.62 -3.6,-3.6s1.62,-3.6 3.6,-3.6s3.6,1.62 3.6,3.6S13.98,15.6 12,15.6z",
    "M12.34,2.02C6.59,1.82 2,6.42 2,12c0,5.52 4.48,10 10,10c3.71,0 6.93,-2.02 8.66,-5.02C13.15,16.73 8.57,8.55 12.34,2.02z",
    "M4,5h16v2H4zM4,9h10v2H4zM4,13h16v2H4zM4,17h10v2H4z",
    "M6,19c0,1.1 0.9,2 2,2h8c1.1,0 2,-0.9 2,-2V7H6zM19,4h-3.5l-1,-1h-5l-1,1H5v2h14z",
    "M7,18h2V6H7v12zM11,22h2V2h-2v20zM3,14h2v-4H3v4zM15,18h2V6h-2v12zM19,10v4h2v-4h-2z",
    "M3,17.25V21h3.75L17.81,9.94l-3.75,-3.75L3,17.25zM20.71,7.04c0.39,-0.39 0.39,-1.02 0,-1.41l-2.34,-2.34c-0.39,-0.39 -1.02,-0.39 -1.41,0l-1.83,1.83 3.75,3.75 1.83,-1.83z",
    "M19,9h-4V3H9v6H5l7,7 7,-7zM5,18v2h14v-2H5z",
    "M12,2A10,10 0,0 0,2 12A10,10 0,0 0,12 22A10,10 0,0 0,22 12A10,10 0,0 0,12 2zM16.6,7.4L14,14L7.4,16.6L10,10zM12,10.9A1.1,1.1 0,0 0,10.9 12A1.1,1.1 0,0 0,12 13.1A1.1,1.1 0,0 0,13.1 12A1.1,1.1 0,0 0,12 10.9z",
    "M15.41,7.41L14,6l-6,6 6,6 1.41,-1.41L10.83,12z", "M10,6L8.59,7.41 13.17,12l-4.58,4.59L10,18l6,-6z"];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing() {
        let mut f = Field::default();
        f.insert("hello big world");
        f.erase(false, true);
        assert_eq!(f.text, "hello big ");
        f.go(0, false); f.go(f.stop(true, true), true); f.insert("yo ");
        assert_eq!(f.text, "yo big ");
        f.go(f.text.len(), false); f.insert("ü\n"); f.erase(false, false);
        assert_eq!((f.text.as_str(), f.caret), ("yo big ", 7));
        f.go(0, false); f.erase(true, false);
        assert_eq!(f.text, "o big ");
    }
}
