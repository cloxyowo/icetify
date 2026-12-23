//! Liquid glass, the drifting aurora behind it, and the logo.
#![allow(deprecated)] // gradient_shader: the new module only wraps the same calls
use crate::{anim::mix, ui::*};
use skia_safe::{canvas::SaveLayerRec, color_filters, gradient_shader as gradient, image_filters as filters, runtime_effect::RuntimeShaderBuilder, BlurStyle,
    Canvas, ClipOp, Color, Color4f, FilterMode, Image, ImageFilter, ImageInfo, MaskFilter, Matrix, Paint, PaintStyle, Path, PathBuilder, Point, Rect, RuntimeEffect,
    SamplingOptions, Shader, TileMode};

/// How deep a point lies in a rounded rectangle, and which way is out.
macro_rules! shape { ($rest:expr) => { concat!("uniform float2 corner; uniform float2 size; uniform float radius; uniform float edge;
float3 shape(float2 p) {
    float2 h = size / 2; float2 c = p - corner - h; float2 q = abs(c) - h + radius;
    bool round_ = q.x > 0 && q.y > 0; float far = round_ ? length(q) : max(q.x, q.y);
    return float3((round_ ? q / max(far, .001) : q.x > q.y ? float2(1, 0) : float2(0, 1)) * sign(c), radius - far);
}
", $rest) } }
/// Clear in the middle. The rim shows what lies further in, mirrored, and pulls the colours apart like a thick piece of glass.
const LENS: &str = shape!("uniform shader content; uniform float amount; uniform float split;
half4 main(float2 p) {
    float3 s = shape(p); float t = clamp(1 - s.z / edge, 0, 1);
    float2 by = s.xy * t * t * amount;
    half4 g = content.eval(p - by);
    if (t <= 0) return g;
    half4 a = content.eval(p - by * (1 + split)); half4 b = content.eval(p - by * (1 + split * .5));
    half4 d = content.eval(p - by * (1 - split * .5)); half4 e = content.eval(p - by * (1 - split));
    return half4((a.r + b.r) / 2, (b.g + g.g + d.g) / 3, (d.b + e.b) / 2, g.a);
}");
/// Keeps the rim free of what is drawn over the rest, so it stays clear while the middle is blurred.
const MIDDLE: &str = shape!("uniform shader content; half4 main(float2 p) { return content.eval(p) * smoothstep(edge * .35, edge, shape(p).z); }");
/// The light in the glass: a thin bright rim, and a soft glow inside that is strongest at the lower right.
const SHEEN: &str = shape!("uniform float light; uniform float line;
half4 main(float2 p) {
    float3 s = shape(p); float2 n = s.xy;
    float t = clamp(1 - s.z / edge, 0, 1);
    float glow = t * t * (.16 + .14 * n.x + .12 * n.y + .07 * abs(n.x));
    float rim = (1 - smoothstep(line * .6, line * 1.5, s.z)) * clamp(.42 + .22 * n.x + .18 * n.y + .26 * abs(n.y), 0, 1);
    return half4(half(clamp(glow + rim, 0, 1) * light));
}");

/// Blurring is only worth it where songs lie below; elsewhere the glass is simply clear.
#[derive(Clone, Copy, PartialEq)]
pub enum Look { Clear, Bent, Soft, Card }
pub struct Glass { lens: RuntimeEffect, middle: RuntimeEffect, sheen: RuntimeEffect }
fn colors(stops: impl Iterator<Item = (f32, Color4f)>) -> (Vec<Color>, Vec<f32>) { stops.map(|(at, c)| (c.to_color(), at)).unzip() }
pub fn down(r: Rect, stops: impl Iterator<Item = (f32, Color4f)>) -> Option<Shader> {
    let (c, p) = colors(stops);
    gradient::linear((Point::new(0.0, r.top), Point::new(0.0, r.bottom)), &c[..], &p[..], TileMode::Clamp, None, None)
}
/// A gradient across the corners at 135 degrees, like in CSS.
pub fn across(r: Rect, stops: impl Iterator<Item = (f32, Color4f)>) -> Option<Shader> {
    let (c, p) = colors(stops);
    let half = (r.width() + r.height()) / 4.0;
    let m = r.center();
    gradient::linear((Point::new(m.x - half, m.y - half), Point::new(m.x + half, m.y + half)), &c[..], &p[..], TileMode::Clamp, None, None)
}
fn vivid(by: f32) -> skia_safe::ColorFilter {
    let (r, g, b) = (0.213 * (1.0 - by), 0.715 * (1.0 - by), 0.072 * (1.0 - by));
    color_filters::matrix_row_major(&[r + by, g, b, 0.0, 0.0, r, g + by, b, 0.0, 0.0, r, g, b + by, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], None)
}
/// A soft shadow that is only drawn outside of its shape.
pub fn shadow(c: &Canvas, r: Rect, radius: f32, down: f32, blur: f32, alpha: f32) {
    let mut p = fill(black(alpha));
    p.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur / 2.0, None));
    let n = c.save();
    c.clip_rrect(round(r, radius), ClipOp::Difference, true);
    c.draw_rrect(round(r.with_offset((0.0, down)), radius), &p);
    c.restore_to_count(n);
}

impl Glass {
    pub fn new() -> Glass {
        let make = |code: &str| RuntimeEffect::make_for_shader(code, None).expect("glass");
        Glass { lens: make(LENS), middle: make(MIDDLE), sheen: make(SHEEN) }
    }
    fn build(effect: &RuntimeEffect, r: Rect, radius: f32, edge: f32, more: &[(&str, f32)]) -> Option<RuntimeShaderBuilder> {
        let mut b = RuntimeShaderBuilder::new(effect.clone());
        b.set_uniform_float("corner", &[r.left, r.top]).ok()?;
        b.set_uniform_float("size", &[r.width(), r.height()]).ok()?;
        b.set_uniform_float("radius", &[radius.min(r.height() / 2.0).min(r.width() / 2.0)]).ok()?;
        b.set_uniform_float("edge", &[edge]).ok()?;
        for (name, v) in more { b.set_uniform_float(name, &[*v]).ok()? }
        Some(b)
    }
    fn through(c: &Canvas, r: Rect, radius: f32, filter: Option<ImageFilter>, alpha: f32) {
        let Some(filter) = filter else { return };
        let n = c.save();
        c.clip_rrect(round(r, radius), None, true);
        let mut p = Paint::default();
        p.set_alpha_f(alpha);
        c.save_layer(&SaveLayerRec::default().bounds(&r).backdrop(&filter).paint(&p));
        c.restore_to_count(n);
    }
    /// Bends what is behind the rim: `edge` is how wide the rim is, `amount` how far it reaches inwards.
    pub fn bend(&self, c: &Canvas, r: Rect, radius: f32, edge: f32, amount: f32, split: f32, alpha: f32) {
        Self::through(c, r, radius, Self::build(&self.lens, r, radius, edge, &[("amount", amount), ("split", split)]).and_then(|b| filters::runtime_shader(&b, "content", None)), alpha);
    }
    /// What the picture below looks like through the glass; alpha is for glass that is fading in.
    pub fn blur(&self, c: &Canvas, r: Rect, radius: f32, look: Look, alpha: f32) {
        let (edge, soft) = match look { Look::Clear => return, Look::Bent => (20.0, 8.0), Look::Soft => (26.0, 14.0), Look::Card => (13.0, 9.0) };
        self.bend(c, r, radius, edge, edge * 1.25, 0.2, alpha);
        let blurred = filters::blur((soft, soft), TileMode::Mirror, None, filters::CropRect::from(r.with_outset((30.0, 30.0))));
        Self::through(c, r, radius, Self::build(&self.middle, r, radius, edge, &[]).and_then(|b| filters::runtime_shader(&b, "content", blurred)), alpha);
    }
    /// A light panel. Nothing scrolls below it, so it only gathers the colours behind it.
    pub fn pane(&self, c: &Canvas, r: Rect, radius: f32) {
        shadow(c, r, radius, 16.0, 44.0, 0.25);
        let mut p = fill(WHITE);
        p.set_shader(down(r, [(0.0, white(0.2)), (0.35, white(0.1)), (1.0, white(0.05))].into_iter())).set_dither(true);
        c.draw_rrect(round(r, radius), &p);
        self.sheen(c, r, radius, 30.0, 0.55);
    }
    /// Dark glass for bars that songs pass under.
    pub fn dark(&self, c: &Canvas, r: Rect, radius: f32) {
        shadow(c, r, radius, 16.0, 44.0, 0.3);
        c.draw_rrect(round(r, radius), &fill(Color4f { a: 0.45, ..COAL }));
        self.sheen(c, r, radius, 26.0, 0.7);
    }
    pub fn sheen(&self, c: &Canvas, r: Rect, radius: f32, edge: f32, light: f32) { self.light(c, r, radius, edge, light, 1.0) }
    fn light(&self, c: &Canvas, r: Rect, radius: f32, edge: f32, light: f32, line: f32) {
        let Some(shader) = Self::build(&self.sheen, r, radius, edge, &[("light", light), ("line", line)]).and_then(|b| b.make_shader(&Matrix::default())) else { return };
        let mut p = fill(WHITE);
        p.set_shader(shader).set_dither(true);
        c.draw_rrect(round(r, radius), &p);
    }
    /// A clear, thick piece of glass that lies over the chosen row. What is on the row stays sharp, only the rim bends.
    pub fn drop(&self, c: &Canvas, r: Rect, radius: f32, alpha: f32) {
        let h = r.height().min(r.width());
        shadow(c, r, radius, h * 0.03, h * 0.1, 0.15 * alpha);
        c.draw_rrect(round(r, radius), &fill(white(0.08 * alpha)));
        self.bend(c, r, radius, h * 0.146, h * 0.13, 0.1, alpha);
        self.light(c, r, radius, h * 0.2, alpha, (h * 0.0055).max(1.0));
    }
}

/// The drifting orbs and the blurred cover. It rests while the window is in the background.
#[derive(Default)]
pub struct Aurora { covers: Vec<(Image, f32, f32)>, clock: f32, last: f64, festive: f32, pub url: String }
struct Orb { x: f32, y: f32, down: f32, dx: f32, dy: f32, from: [f32; 4], to: [f32; 4] }
const ORBS: [Orb; 3] = [
    Orb { x: 10.0, y: 0.0, down: 0.0, dx: 34.0, dy: 0.0, from: [107.0, 76.0, 230.0, 0.55], to: [209.0, 31.0, 58.0, 0.6] },
    Orb { x: 90.0, y: 40.0, down: 0.0, dx: -26.0, dy: 6.0, from: [31.0, 162.0, 201.0, 0.47], to: [18.0, 138.0, 74.0, 0.55] },
    Orb { x: 20.0, y: 15.0, down: 100.0, dx: 42.0, dy: 0.0, from: [208.0, 69.0, 122.0, 0.35], to: [224.0, 160.0, 48.0, 0.4] }];
fn towards(now: f32, goal: f32, step: f32) -> f32 { if now < goal { (now + step).min(goal) } else { (now - step).max(goal) } }

impl Aurora {
    /// Hands over the cover of the playing song, or nothing.
    pub fn cover(&mut self, url: &str, image: Option<Image>) {
        self.url = url.into();
        for c in &mut self.covers { c.2 = 0.0 }
        if let Some(i) = image { self.covers.push((i, 0.0, 1.0)) }
    }
    pub fn step(&mut self, ui: &mut Ui, moving: bool, festive: bool) {
        let passed = ((ui.now - self.last) as f32).clamp(0.0, 1.0);
        self.last = ui.now;
        if moving && !ui.calm { self.clock += passed.min(0.25); ui.later(0.2) }
        let goal = festive as u8 as f32;
        self.festive = towards(self.festive, goal, passed / 1.2);
        for c in &mut self.covers { c.1 = towards(c.1, c.2, passed / 0.8) }
        self.covers.retain(|c| c.1 > 0.0 || c.2 > 0.0);
        if self.festive != goal || self.covers.iter().any(|c| c.1 != c.2) { ui.later(0.05) }
    }
    pub fn draw(&self, c: &Canvas, w: f32, h: f32) {
        let t = (1.0 - (std::f32::consts::PI * self.clock / 14.0).cos()) / 2.0;
        c.clear(INK);
        let all = at(0.0, 0.0, w, h);
        for o in &ORBS {
            let (x, y) = ((o.x + o.dx * t) * w / 100.0, o.y * w / 100.0 + (o.down + o.dy * t) * h / 100.0);
            let k: Vec<f32> = (0..4).map(|i| mix(o.from[i], o.to[i], self.festive)).collect();
            let color = |a: f32| Color4f::new(k[0] / 255.0, k[1] / 255.0, k[2] / 255.0, a).to_color();
            let mut p = Paint::default();
            p.set_dither(true).set_shader(gradient::radial((x, y), w * 0.45, &[color(k[3]), color(0.0)][..], None, TileMode::Clamp, None, None));
            c.draw_rect(all, &p);
        }
        let size = 1.05 + 0.15 * t;
        for (image, level, _) in &self.covers {
            let mut p = Paint::default();
            p.set_alpha_f(level * 0.55);
            c.draw_image_rect_with_sampling_options(image, None, at(w * (1.0 - size) / 2.0, h * (1.0 - size) / 2.0, w * size, h * size),
                SamplingOptions::from(FilterMode::Linear), &p);
        }
    }
}
/// A tiny blurred copy of a cover. Bright covers are toned down so white text stays readable.
pub fn wash(image: &Image) -> Option<Image> {
    let mut s = skia_safe::surfaces::raster(&ImageInfo::new_n32_premul((128, 80), None), None, None)?;
    let (w, h) = (image.width() as f32, image.height() as f32);
    let size = (160.0 / w).max(160.0 / h);
    let dark = color_filters::matrix_row_major(&[0.72, 0.0, 0.0, 0.0, 0.0, 0.0, 0.72, 0.0, 0.0, 0.0, 0.0, 0.0, 0.72, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], None);
    let mut p = Paint::default();
    p.set_image_filter(filters::blur((9.0, 9.0), None, None, None).and_then(|f| filters::color_filter(vivid(1.5), f, None))
        .and_then(|f| filters::color_filter(dark, f, None)));
    s.canvas().draw_image_rect_with_sampling_options(image, None, at(64.0 - w * size / 2.0, 40.0 - h * size / 2.0, w * size, h * size),
        SamplingOptions::from(FilterMode::Linear), &p);
    Some(s.image_snapshot())
}

/// The ice crystal; the same shapes as logo.svg.
pub fn logo(c: &Canvas, r: Rect) {
    const FACETS: [(&[(i32, i32)], u32); 12] = [
        (&[(158, 166), (206, 126), (212, 196)], 0xFFFFFF), (&[(206, 126), (318, 184), (212, 196)], 0xE6F6FF), (&[(318, 184), (322, 256), (212, 196)], 0xB9E4FF),
        (&[(318, 184), (430, 241), (322, 256)], 0xD3EEFF), (&[(430, 241), (430, 271), (322, 256)], 0x8FCFFF), (&[(430, 271), (318, 328), (322, 256)], 0x5C9DF2),
        (&[(318, 328), (212, 316), (322, 256)], 0x6E86F0), (&[(318, 328), (206, 386), (212, 316)], 0x7B6CE8), (&[(206, 386), (158, 346), (212, 316)], 0x5E6FE6),
        (&[(158, 346), (158, 256), (212, 316)], 0x79B8FA), (&[(158, 256), (212, 196), (212, 316)], 0x97D2FF), (&[(158, 256), (158, 166), (212, 196)], 0xC4E9FF)];
    let shape = |pts: &[(i32, i32)]| -> Path {
        let pts: Vec<Point> = pts.iter().map(|p| Point::new(p.0 as f32, p.1 as f32)).collect();
        PathBuilder::new().add_polygon(&pts, true).detach()
    };
    let stroke = |color: Color4f, width: f32| { let mut p = fill(color); p.set_style(PaintStyle::Stroke).set_stroke_width(width).set_stroke_join(skia_safe::PaintJoin::Round); p };
    let slant = |x: f32, y: f32, w: f32, h: f32, to: f32, list: &[u32], stops: &[f32]| {
        let list: Vec<Color> = list.iter().map(|c| rgb(*c).to_color()).collect();
        gradient::linear((Point::new(x, y), Point::new(x + w * to, y + h)), &list[..], stops, TileMode::Clamp, None, None)
    };
    let n = c.save();
    c.translate((r.left, r.top)).scale((r.width() / 294.0, r.height() / 288.0)).translate((-147.0, -112.0));
    let outline = shape(&[(158, 166), (206, 126), (430, 241), (430, 271), (206, 386), (158, 346)]);
    c.draw_path(&outline, &fill(ICE));
    let mut rim = stroke(WHITE, 14.0);
    rim.set_shader(slant(158.0, 126.0, 272.0, 260.0, 0.8, &[0xFFFFFF, 0xA9DDFF, 0x7467E6], &[0.0, 0.5, 1.0]));
    c.draw_path(&outline, &rim);
    for (pts, color) in FACETS { let p = shape(pts); c.draw_path(&p, &fill(rgb(color))); c.draw_path(&p, &stroke(rgb(color), 1.0)); }
    let mut table = fill(WHITE);
    table.set_shader(slant(212.0, 196.0, 110.0, 120.0, 0.7, &[0xFFFFFF, 0x8FD2FF], &[0.0, 1.0]));
    c.draw_path(&shape(&[(212, 196), (322, 256), (212, 316)]), &table);
    let edges = "M212,196 L322,256 L212,316Z M206,126 L212,196 L158,166 M158,346 L212,316 L206,386 M430,241 L322,256 L430,271 M318,184 L212,196 M318,184 L322,256 M318,328 L212,316 M318,328 L322,256 M158,256 L212,196 M158,256 L212,316";
    if let Some(p) = Path::from_svg(edges) { c.draw_path(&p, &stroke(white(0.55), 2.5)); }
    c.restore_to_count(n);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Draws the scene the glass is modelled on, to compare by eye: ICETIFY_PICTURE=<file.png> cargo test glass
    #[test]
    fn the_rim_bends_and_the_middle_stays_clear() {
        let mut s = skia_safe::surfaces::raster_n32_premul((1600, 900)).unwrap();
        let c = s.canvas();
        let all = at(0.0, 0.0, 1600.0, 900.0);
        let mut p = fill(WHITE);
        p.set_shader(gradient::linear((Point::new(0.0, 300.0), Point::new(1600.0, 700.0)), &[rgb(0xBCC6C7).to_color(), rgb(0x9AA4A6).to_color(), rgb(0x6E7880).to_color()][..], None, TileMode::Clamp, None, None));
        c.draw_rect(all, &p);
        for i in 0..8 { let d = 178.0 + 241.0 * i as f32; c.draw_rect(at(d, 0.0, 2.0, 900.0), &fill(black(0.05))); c.draw_rect(at(0.0, d - 64.0 - 28.0 * i as f32, 1600.0, 2.0), &fill(black(0.05))); }
        let g = Glass::new();
        let bar = at(277.0, 330.0, 1054.0, 243.0);
        c.draw_rrect(round(bar, bar.height() / 2.0), &fill(COAL));
        c.draw_rect(at(690.0, 380.0, 20.0, 140.0), &fill(WHITE));
        g.drop(c, at(595.0, 281.0, 409.0, 343.0), 130.0, 1.0);
        let image = s.image_snapshot();
        if let Some(file) = std::env::var_os("ICETIFY_PICTURE") { std::fs::write(file, image.encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap() }
        let map = s.peek_pixels().unwrap();
        let light = |x, y| { let c = map.get_color((x, y)); (c.r() as i32 + c.g() as i32 + c.b() as i32) / 3 };
        assert!(light(800, 450) < 45 && light(700, 450) == 255 && light(712, 450) < 45, "the middle is clear");
        assert!(light(800, 300) > 120, "the surroundings shine in above the bar");
        assert!(light(640, 330) < 80, "the corner shows what lies further in");
        assert!((640..700).any(|x| { let c = map.get_color((x, 312)); c.b() as i32 - c.r() as i32 > 40 }), "blue edges");
    }
}
