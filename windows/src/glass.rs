//! Liquid glass, the drifting aurora behind it, and the logo.
#![allow(deprecated)] // gradient_shader: the new module only wraps the same calls
use crate::{anim::mix, ui::*};
use skia_safe::{canvas::SaveLayerRec, color_filters, gradient_shader as gradient, image_filters as filters, runtime_effect::RuntimeShaderBuilder, BlurStyle,
    Canvas, ClipOp, Color, Color4f, FilterMode, Image, ImageFilter, ImageInfo, MaskFilter, Paint, PaintStyle, Path, PathBuilder, Point, Rect, RuntimeEffect,
    SamplingOptions, Shader, TileMode};

/// Bends whatever is behind the edges, like the LENS shader on Android.
const LENS: &str = "uniform shader content; uniform float2 corner; uniform float2 size; uniform float radius; uniform float edge; uniform float amount;
half4 main(float2 p) {
    float2 half_ = size / 2; float2 c = p - corner - half_; float2 q = abs(c) - half_ + radius;
    bool round_ = q.x > 0 && q.y > 0; float far = round_ ? length(q) : max(q.x, q.y);
    float t = clamp(1 + (far - radius) / edge, 0, 1);
    float2 n = round_ ? q / max(far, .001) : q.x > q.y ? float2(1, 0) : float2(0, 1);
    return content.eval(p - n * sign(c) * t * t * amount);
}";

/// Blurring is only worth it where songs lie below; elsewhere the colours are enough.
#[derive(Clone, Copy, PartialEq)]
pub enum Look { Vivid, Bent, Soft }
pub struct Glass { lens: RuntimeEffect }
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
    pub fn new() -> Glass { Glass { lens: RuntimeEffect::make_for_shader(LENS, None).expect("lens") } }

    fn behind(&self, r: Rect, radius: f32) -> Option<ImageFilter> {
        let blur = filters::blur((9.0, 9.0), TileMode::Mirror, None, filters::CropRect::from(r.with_outset((30.0, 30.0))))?;
        let vivid = filters::color_filter(vivid(1.4), blur, None)?;
        let mut b = RuntimeShaderBuilder::new(self.lens.clone());
        for (name, v) in [("corner", &[r.left, r.top][..]), ("size", &[r.width(), r.height()]), ("radius", &[radius.min(r.height() / 2.0)]), ("edge", &[22.0]), ("amount", &[26.0])] {
            b.set_uniform_float(name, v).ok()?;
        }
        filters::runtime_shader(&b, "content", vivid)
    }
    /// What the picture below looks like through the glass; alpha is for glass that is fading in.
    pub fn blur(&self, c: &Canvas, r: Rect, radius: f32, look: Look, alpha: f32) {
        let filter = match look {
            Look::Vivid => filters::color_filter(vivid(1.4), None, None),
            Look::Bent => self.behind(r, radius),
            Look::Soft => filters::blur((14.0, 14.0), TileMode::Mirror, None, None).and_then(|b| filters::color_filter(vivid(1.4), b, None)),
        };
        let Some(filter) = filter else { return };
        let n = c.save();
        c.clip_rrect(round(r, radius), None, true);
        let mut p = Paint::default();
        p.set_alpha_f(alpha);
        c.save_layer(&SaveLayerRec::default().bounds(&r).backdrop(&filter).paint(&p));
        c.restore_to_count(n);
    }
    pub fn pane(&self, c: &Canvas, r: Rect, radius: f32) {
        shadow(c, r, radius, 18.0, 50.0, 0.25);
        c.draw_rrect(round(r, radius), &fill(Color4f::new(16.0 / 255.0, 24.0 / 255.0, 40.0 / 255.0, 0.2)));
        let mut p = fill(WHITE);
        p.set_shader(down(r, [(0.0, white(0.18)), (1.0, white(0.03))].into_iter())).set_dither(true);
        c.draw_rrect(round(r, radius), &p);
        self.rim(c, r, radius);
    }
    pub fn rim(&self, c: &Canvas, r: Rect, radius: f32) {
        let mut p = fill(WHITE);
        p.set_shader(across(r, [(0.0, white(0.55)), (0.45, white(0.06)), (1.0, white(0.25))].into_iter())).set_style(PaintStyle::Stroke).set_stroke_width(1.0);
        c.draw_rrect(round(r.with_inset((0.5, 0.5)), radius - 0.5), &p);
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
