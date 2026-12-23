//! The full player with its lyrics, and everything that floats: dialogs, messages, tooltips, window buttons and snow.
use crate::{anim::*, app::*, eq, glass, ui::*, view::{scaled_rect}};
use skia_safe::{canvas::SaveLayerRec, image_filters, Canvas, Color4f, FilterMode, Image, ImageInfo, MipmapMode, Paint, PaintStyle, Point, Rect, SamplingOptions};

const LABEL: Type = font(14.0, 600);
const BODY: Type = font(14.0, 400);
fn gone(t: f32) -> f32 { t * t * (2.0 - t).max(0.0) } // close to cubic-bezier(.4,0,1,1)

/// The lit line of the lyrics, drawn on top of the finished picture.
#[derive(Clone, Copy)]
pub struct Lit { line: usize, x: f32, y: f32, size: Type, pub wait: u64 }

impl App {
    pub fn player(&mut self, c: &Canvas, w: f32, h: f32) {
        let (now, all) = (self.ui.now, at(0.0, 0.0, w, h));
        let (mut seen, mut lift) = (((now - self.full_at) as f32 / 0.26).clamp(0.0, 1.0), 0.0);
        if let Some(since) = self.closing {
            let t = (now - since) as f32 / 0.28;
            if t >= 1.0 { self.closing = None; self.prints.clear(); return }
            seen *= 1.0 - gone(t);
            lift = if self.ui.calm { 0.0 } else { gone(t) * h };
            self.ui.busy = true;
        }
        if seen < 1.0 { self.ui.busy = true }
        if !self.full { self.ui.hits.shrink_to(64) }
        let below = self.ui.hits.len();
        faded(c, all, seen, || {
            let n = c.save();
            c.translate((0.0, lift));
            if self.full { self.ui.wall(all) }
            c.draw_rect(all, &fill(black(0.4)));
            let (pad, gap) = ((0.05 * w).clamp(28.0, 84.0), (0.05 * w).clamp(28.0, 80.0));
            self.stage(c, pad, h);
            let x = pad + 400.0 + gap;
            let t = self.ui.run(self.full_at + 0.11, SLIDE);
            let m = c.save();
            c.translate((0.0, 90.0 * (1.0 - t)));
            self.lyrics(c, at(x, 52.0, w - pad - x, h - 80.0), h);
            c.restore_to_count(m);
            c.restore_to_count(n);
        });
        if !self.full { self.ui.hits.truncate(below) }
    }

    /// The cover flies over from the sidebar while the rest rises.
    fn stage(&mut self, c: &Canvas, x: f32, h: f32) {
        let Some(t) = self.current() else { return };
        let d = (h * if h <= 740.0 { 0.38 } else { 0.48 }).min(400.0);
        let top = 52.0 + (h - 80.0 - d - 26.0 - 223.0) / 2.0;
        let place = at(x + (400.0 - d) / 2.0, top, d, d);

        let rise = self.ui.run(self.full_at + 0.04, SLIDE);
        let r = at(x, top + d + 26.0 + 90.0 * (1.0 - rise), 400.0, 223.0);
        self.ui.glass.pane(c, r, 34.0);
        self.marquee(c, 2, &t.title, font(22.0, 700), at(x + 20.0, r.top + 18.0, 314.0, 29.0));
        self.artist(c, &t, x + 20.0, r.top + 48.0, 314.0, font(16.0, 400), DIM);
        self.heart(c, id("heart", 2), &t, x + 361.0, r.top + 44.0, 1.0);
        self.seekbar(c, at(x + 20.0, r.top + 75.7, 360.0, 21.0), 1);
        let now = match self.seek_to() { Some(p) => p as f64 * self.duration, None => self.position() };
        let time = font(12.0, 400).digits();
        let (a, z) = (self.ui.text(&crate::view::clock(now), time), self.ui.text(&crate::view::clock(self.duration), time));
        a.draw(c, x + 20.0, r.top + 106.0, DIM);
        z.draw(c, x + 380.0 - z.w, r.top + 106.0, DIM);
        self.buttons(c, x + 200.0, r.top + 171.0, &[-156.0, -84.0, 0.0, 84.0, 156.0], 48.0, 22.0, 36.0, 72.0, 38.0);

        let fly = self.ui.run(self.full_at, SLIDE);
        let from = if self.cover_box.width() > 0.0 { self.cover_box } else { place };
        // While it is dragged it sticks to the mouse, then it springs back
        let by = match self.drag { Drag::Swipe(start) => self.ui.mouse.x - start, _ => {
            let back = Spring(0.65, 400.0);
            let since = (self.ui.now - self.swiped.1) as f32;
            if since < back.seconds() && !self.ui.calm { self.ui.busy = true; self.swiped.0 * (1.0 - back.at(since)) } else { 0.0 }
        } };
        let size = self.ui.spring(id("cover", 2), if self.playing { 1.0 } else { 0.84 }, ART) * mix(from.width() / d, 1.0, fly);
        let m = Point::new(mix(from.center_x(), place.center_x(), fly) + by, mix(from.center_y(), place.center_y(), fly));
        let n = c.save();
        c.translate(m).rotate(by / 80.0, None);
        let r = scaled_rect(at(-d / 2.0, -d / 2.0, d, d), size);
        glass::shadow(c, r, 32.0 * size, 30.0 * size, 70.0 * size, 0.5);
        self.covers(c, r, 32.0 * size);
        c.restore_to_count(n);
        self.ui.hit(place, id("swipe", 0), Act::Swipe, "");
        self.art_width = d;
    }

    // ---- Lyrics ----
    fn lyrics(&mut self, c: &Canvas, r: Rect, h: f32) {
        let mut pills: Vec<(String, bool, Act)> = STYLES.iter().map(|s| (s.to_string(), self.lib.style == *s, Act::Style(s))).collect();
        pills.push(("Earlier".into(), false, Act::Shift(0.5)));
        pills.push(("Later".into(), false, Act::Shift(-0.5)));
        let o = self.offset();
        if o != 0.0 { pills.push(("Reset".into(), false, Act::Shift(0.0))) }
        let (mut x, mut y) = (r.left, r.top);
        for (label, on, act) in pills {
            let wide = self.ui.pill_width(&label);
            // The timing buttons are a group of their own
            let apart = if matches!(act, Act::Shift(by) if by > 0.0) { 13.0 } else { 0.0 };
            if x + apart + wide > r.right - 42.0 && x > r.left { x = r.left; y += 45.0 }
            else if apart > 0.0 { c.draw_rect(at(x + 2.0, y + 9.0, 1.0, 19.0), &fill(white(0.25))); x += apart }
            self.ui.pill(c, at(x, y, wide, 37.0), &label, on, act);
            x += wide + 8.0;
        }
        let m = Point::new(r.right - 19.0, r.top + 19.0);
        c.draw_circle(m, 19.0, &fill(white(0.14)));
        self.ui.button(c, id("down", 0), Icon::Down, m.x, m.y, 38.0, 28.0, (WHITE, WHITE), Act::CloseFull, "Close player");

        let y = y + 48.0;
        let area = at(r.left - 16.0, y, r.width() + 16.0, r.bottom - y);
        self.ui.areas.push((area, Area::Lines));
        let seen = ((self.ui.now - self.words_at) as f32 / 0.4).clamp(0.0, 1.0);
        if seen < 1.0 { self.ui.busy = true }
        if self.words_are != WordsAre::Ready {
            let (text, act) = match self.words_are { WordsAre::Loading => ("Loading lyrics…", Act::None), WordsAre::Failed => ("Couldn't load lyrics. Click to retry.", Act::RetryLyrics), _ => ("No lyrics for this one", Act::None) };
            let t = self.ui.text(text, BODY);
            let place = at(r.left + (r.width() - 20.0 - t.w) / 2.0, y + 0.2 * h + 60.0, t.w, t.h);
            t.draw(c, place.left, place.top, white(0.7 * seen));
            if matches!(act, Act::RetryLyrics) { self.ui.hit(place.with_outset((20.0, 12.0)), id("retry", 0), act, "") }
            return
        }
        self.ui.clip = area;
        let fade = area.height();
        masked(c, area, &[(0.0, 0.0), (fade * 0.12, 1.0), (fade * 0.85, 1.0), (fade, 0.0)], || faded(c, area, seen, || self.lines(c, at(r.left, y, r.width() - 20.0, area.height()), h)));
        self.ui.clip = at(0.0, 0.0, 9999.0, 9999.0);
    }

    /// Places every word once; only a new song or window size changes that.
    fn lay(&mut self, w: f32, size: Type, synced: bool) {
        let key = id("lay", (w as u32, size, self.words.len(), self.words.first().map(|l| l.text.clone()), self.words_at.to_bits()));
        if self.boxes.0 == key { return }
        let (space, tall) = (self.ui.width(" ", size), size.px() * 1.28);
        let (mut out, mut y) = (vec![], 0.0);
        let lines = std::mem::take(&mut self.words);
        for line in &lines {
            let mut b = LineBox { y, h: 0.0, words: vec![] };
            let (mut x, mut row) = (0.0, 0.0);
            if !line.text.is_empty() || !synced {
                for word in line.text.split(' ') {
                    let wide = self.ui.width(word, size);
                    if x > 0.0 && x + wide > w { x = 0.0; row += 1.0 }
                    b.words.push((word.into(), x, 11.0 + row * tall, wide));
                    x += wide + space;
                }
            }
            b.h = 22.0 + (row + 1.0) * tall;
            y += b.h;
            out.push(b);
        }
        self.words = lines;
        self.prints.clear();
        self.boxes = (key, out, y);
    }
    fn lines(&mut self, c: &Canvas, r: Rect, h: f32) {
        let now = self.ui.now;
        let synced = self.words[0].time >= 0.0;
        let size = if synced { font((0.026 * self.ui.window_w).clamp(26.0, 38.0), 800) } else { font(22.0, 800) };
        self.lay(r.width(), size, synced);
        let (_, boxes, total) = std::mem::replace(&mut self.boxes, (0, vec![], 0.0));
        let browsing = self.browse_until > now;
        if browsing { self.ui.later(self.browse_until - now) }

        let at_now = self.position() + self.offset() + 0.15;
        let on = if synced { self.words.iter().rposition(|l| l.time <= at_now).map_or(-1, |i| i as isize) } else { -1 };
        let mut lined = std::mem::take(&mut self.lined);
        if synced && (on != self.active || self.browsed && !browsing) {
            self.active = on;
            if on >= 0 && !browsing { lined.glide(0.2 * h + boxes[on as usize].y - r.height() * 0.28, 0.65, now) }
        }
        self.browsed = browsing;
        let moving = lined.step(0.8 * h + total - r.height(), now, self.ui.calm);
        self.ui.busy |= moving;
        let top = r.top + 0.2 * h - lined.pos;
        self.lined = lined;
        // Colour alone looks the same at half the frame rate; words that move get every frame
        let wait = if matches!(self.lib.style.as_str(), "Bounce" | "Wave" | "Rise") && !self.ui.calm { 15 } else { 33 };
        let running = synced && self.playing && !self.loading;
        if running {
            // The next line needs a new picture
            if let Some(next) = self.words.get((on + 1) as usize) { self.ui.wake = self.ui.wake.min(self.ui.now + (next.time - at_now).max(0.005)) }
        }
        let words = std::mem::take(&mut self.words);
        for (i, b) in boxes.iter().enumerate() {
            let (y, away) = (top + b.y, if on < 0 { 1.0 } else { (i as f32 - on as f32).abs() });
            let (lit, key) = (synced && i as isize == on, id("line", i));
            if y > r.bottom + 40.0 || y + b.h < r.top - 40.0 { continue }
            let place = at(r.left, y, r.width(), b.h);
            if !synced { for w in &b.words { self.ui.text(&w.0, size).draw(c, r.left + w.1, y + w.2, WHITE) } continue }
            let over = self.ui.over(key);
            let s = self.ui.spring(id("ln", (i, 0)), if lit { 1.0 } else { 0.86 }, LINE);
            let mut o = self.ui.fade(id("ln", (i, 1)), if lit { 1.0 } else if over { 0.85 } else { (0.55 - away * 0.07).max(0.22) }, 0.4);
            let soft = self.ui.fade(id("ln", (i, 2)), if lit || browsing { 0.0 } else { away.min(4.0) }, 0.4);
            // The line that is typed next steps aside first
            if self.lib.style == "Typewriter" && i as isize == on + 1 && !words[i].text.is_empty() {
                let left = words[i].time - at_now;
                o *= (left / 0.6).clamp(0.0, 1.0) as f32;
                if running { if left < 0.6 { self.ui.busy = true } else { self.ui.wake = self.ui.wake.min(now + left - 0.6) } }
            }
            self.ui.hit(place, key, Act::Line(words[i].time), "");
            if o <= 0.0 { continue }
            let n = c.save();
            c.translate((r.left, y + b.h / 2.0)).scale((s, s)).translate((0.0, -b.h / 2.0));
            if lit && running && s == 1.0 && o == 1.0 && !self.ui.busy && y > r.top + r.height() * 0.12 && y + b.h < r.top + r.height() * 0.85
                && self.dialog.is_none() && self.closing.is_none() && self.flakes.is_empty() { self.lit = Some(Lit { line: i, x: r.left, y, size, wait }) }
            else if lit { self.lit_line(c, &words, i, b, size, at_now, o); if running { if wait < 30 { self.ui.busy = true } else { self.ui.later(0.033) } } }
            else if words[i].text.is_empty() { for d in 0..3 { c.draw_circle((7.0 + 26.0 * d as f32, b.h / 2.0), 7.0, &fill(white(o))); } }
            else if soft < 0.2 { for w in &b.words { self.ui.text(&w.0, size).draw(c, w.1, w.2, white(o)) } }
            else {
                let step = (soft * 2.0).round().max(1.0) as u8;
                if let Some(p) = self.print(c, (i, step), b, size, r.width()) {
                    let mut paint = Paint::default();
                    paint.set_alpha_f(o);
                    let k = self.ui.scale;
                    c.draw_image_rect_with_sampling_options(&p, None, at(-14.0, -14.0, p.width() as f32 / k, p.height() as f32 / k), SamplingOptions::new(FilterMode::Linear, MipmapMode::None), &paint);
                }
            }
            c.restore_to_count(n);
        }
        self.words = words;
        self.boxes = (id("lay", (r.width() as u32, size, self.words.len(), self.words.first().map(|l| l.text.clone()), self.words_at.to_bits())), boxes, total);
        self.prints.retain(|_, p| now - p.1 < 1.0);
    }
    pub fn lit_overlay(&mut self, c: &Canvas, l: &Lit) {
        let now = self.position() + self.offset() + 0.15;
        let (words, boxes) = (std::mem::take(&mut self.words), std::mem::replace(&mut self.boxes, (0, vec![], 0.0)));
        if let Some(b) = boxes.1.get(l.line) {
            let n = c.save();
            c.translate((l.x, l.y));
            self.lit_line(c, &words, l.line, b, l.size, now, 1.0);
            c.restore_to_count(n);
        }
        self.words = words; self.boxes = boxes;
    }
    /// A blurred line is painted once and then reused as a picture.
    fn print(&mut self, c: &Canvas, key: (usize, u8), b: &LineBox, size: Type, w: f32) -> Option<Image> {
        let (k, now) = (self.ui.scale, self.ui.now);
        if let Some(p) = self.prints.get_mut(&key) { p.1 = now; return Some(p.0.clone()) }
        let wide = b.words.iter().fold(0f32, |m, w| m.max(w.1 + w.3)).min(w);
        let mut s = c.new_surface(&ImageInfo::new_n32_premul((((wide + 28.0) * k).ceil() as i32, ((b.h + 28.0) * k).ceil() as i32), None), None)?;
        let to = s.canvas();
        to.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
        to.scale((k, k)).translate((14.0, 14.0));
        let mut p = Paint::default();
        let sigma = key.1 as f32 / 2.0;
        p.set_image_filter(image_filters::blur((sigma, sigma), None, None, None));
        to.save_layer(&SaveLayerRec::default().paint(&p));
        for w in &b.words { self.ui.text(&w.0, size).draw(to, w.1, w.2, WHITE) }
        to.restore();
        let image = s.image_snapshot();
        self.prints.insert(key, (image.clone(), now));
        Some(image)
    }
    /// Words light up one by one, paced by the line's length.
    #[allow(clippy::too_many_arguments)]
    fn lit_line(&mut self, c: &Canvas, words: &[crate::net::Line], i: usize, b: &LineBox, size: Type, now: f64, o: f32) {
        let line = &words[i];
        let end = words.get(i + 1).map_or(line.time + 5.0, |l| l.time);
        let chars = line.text.chars().count() as f64;
        if line.text.is_empty() {
            // Instrumental break: three dots that fill up and breathe
            let lit = (now - line.time) / (end - line.time).max(0.001) * 6.0;
            let t = (self.ui.now / 0.9).rem_euclid(2.0) as f32;
            let breath = if self.ui.calm { 1.0 } else { mix(0.8, 1.2, smooth(if t > 1.0 { 2.0 - t } else { t })) };
            for d in 0..3 {
                let part = (lit - 2.0 * d as f64).clamp(0.0, 1.0) as f32;
                c.draw_circle((7.0 + 26.0 * d as f32, b.h / 2.0), 7.0 * breath, &fill(white((0.33 + 0.67 * part) * o)));
            }
            return
        }
        let long = (end - line.time).min(chars * 0.09 + 0.5).max(0.001);
        let lit = (now - line.time) / long * chars;
        let (style, tall, mut from) = (self.lib.style.clone(), size.px() * 1.28, 0.0);
        for (j, (word, x, y, wide)) in b.words.iter().enumerate() {
            let n = word.chars().count().max(1) as f64;
            let part = ((lit - from) / n).clamp(0.0, 1.0) as f32;
            from += n + 1.0;
            let arc = (part * std::f32::consts::PI).sin();
            let (mut color, mut up, mut s) = (0.33 + 0.67 * part, 0.0, 1.0);
            match style.as_str() {
                "Glow" if part > 0.0 && !word.is_empty() => {
                    let key = (1_000_000 + i * 1000 + j, 24);
                    if let Some(p) = self.halo(c, key, word, size, *wide, tall) {
                        let (mut paint, k) = (Paint::default(), self.ui.scale);
                        paint.set_alpha_f(part * 0.8 * o);
                        c.draw_image_rect_with_sampling_options(&p, None, at(x - 36.0, y - 36.0, p.width() as f32 / k, p.height() as f32 / k), SamplingOptions::from(FilterMode::Linear), &paint);
                    }
                }
                "Bounce" => { up = -arc * 12.0; s = 1.0 + arc * 0.12 }
                "Wave" => up = (now * 5.5 - j as f64 * 0.8).sin() as f32 * 4.0,
                "Rise" => { up = (1.0 - part) * 14.0; color = 0.15 + 0.85 * part }
                "Typewriter" => color = if part > 0.0 { 1.0 } else { 0.0 },
                _ => {}
            }
            if self.ui.calm { up = 0.0; s = 1.0 }
            let t = self.ui.text(word, size);
            scaled(c, s, Point::new(x + wide / 2.0, y + up + tall / 2.0), || t.draw(c, *x, y + up, white(color * o)));
        }
    }
    fn halo(&mut self, c: &Canvas, key: (usize, u8), word: &str, size: Type, w: f32, h: f32) -> Option<Image> {
        let (k, now) = (self.ui.scale, self.ui.now);
        if let Some(p) = self.prints.get_mut(&key) { p.1 = now; return Some(p.0.clone()) }
        let mut s = c.new_surface(&ImageInfo::new_n32_premul((((w + 72.0) * k).ceil() as i32, ((h + 72.0) * k).ceil() as i32), None), None)?;
        let to = s.canvas();
        to.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
        to.scale((k, k)).translate((36.0, 36.0));
        let mut p = Paint::default();
        p.set_image_filter(image_filters::blur((12.0, 12.0), None, None, None));
        to.save_layer(&SaveLayerRec::default().paint(&p));
        self.ui.text(word, size).draw(to, 0.0, 0.0, ICE);
        to.restore();
        let image = s.image_snapshot();
        self.prints.insert(key, (image.clone(), now));
        Some(image)
    }

    // ---- Dialogs ----
    /// Song menu and dialogs spring up like the Android sheet.
    pub fn sheet(&mut self, c: &Canvas, w: f32, h: f32) {
        let open = self.dialog_open as u8 as f32;
        let dim = self.ui.fade_from(id("sheet", 0), 0.0, open, 0.25);
        let seen = self.ui.fade_from(id("sheet", 1), 0.0, open, 0.2);
        if self.dialog.is_none() { return }
        let up = self.ui.spring(id("sheet", 2), open, SLIDE);
        if !self.dialog_open && dim <= 0.0 { self.dialog = None; return }
        let all = at(0.0, 0.0, w, h);
        c.draw_rect(all, &fill(black(0.45 * dim)));
        if self.dialog_open { self.ui.hits.clear(); self.ui.areas.clear(); self.ui.hit(all, id("backdrop", 0), Act::CloseDialog, "") }
        let wide = if matches!(self.dialog, Some(Dialog::Equalizer)) { 580f32 } else { 400.0 }.min(0.9 * w);
        let long = self.sheet_body(None, 0.0, 0.0, wide - 40.0);
        let tall = long.min(0.8 * h);
        let r = at((w - wide) / 2.0, (h - tall - 40.0) / 2.0 + if self.ui.calm { 0.0 } else { 70.0 * (1.0 - up) }, wide, tall + 40.0);
        let below = self.ui.hits.len();
        self.ui.wall(r);
        let mut sheet = std::mem::take(&mut self.sheet);
        self.ui.busy |= sheet.step(long - tall, self.ui.now, self.ui.calm);
        let area = at(r.left + 20.0, r.top + 20.0, wide - 40.0, tall);
        let y = area.top - sheet.pos;
        let room = if sheet.max > 0.0 { 12.0 } else { 0.0 };
        self.sheet = sheet;
        scaled(c, if self.ui.calm { 1.0 } else { mix(0.94, 1.0, up) }, r.center(), || {
            self.ui.glass.blur(c, r, 28.0, glass::Look::Soft, seen);
            faded(c, r.with_outset((90.0, 90.0)), seen, || {
                glass::shadow(c, r, 28.0, 18.0, 50.0, 0.25);
                c.draw_rrect(round(r, 28.0), &fill(Color4f::new(20.0 / 255.0, 26.0 / 255.0, 44.0 / 255.0, 0.86)));
                let mut p = fill(WHITE);
                p.set_shader(glass::down(r, [(0.0, white(0.08)), (1.0, white(0.0))].into_iter()));
                c.draw_rrect(round(r, 28.0), &p);
                self.ui.glass.sheen(c, r, 28.0, 26.0, 0.75);
                let n = c.save();
                if room > 0.0 { c.clip_rect(area.with_outset((3.0, 3.0)), None, true); }
                self.ui.clip = area.with_outset((3.0, 3.0));
                self.ui.areas.push((area, Area::Dialog));
                self.sheet_body(Some(c), area.left, y, area.width() - room);
                c.restore_to_count(n);
                self.thumb(c, Area::Dialog, area);
                self.ui.clip = at(0.0, 0.0, 9999.0, 9999.0);
                self.ui.button(c, id("shut", 0), Icon::Close, r.right - 30.0 - room, r.top + 32.0, 34.0, 20.0, (DIM, WHITE), Act::CloseDialog, "Close");
            });
        });
        if !self.dialog_open { self.ui.hits.truncate(below) }
    }
    /// Draws what is in the dialog, or only measures it. Returns the height.
    fn sheet_body(&mut self, c: Option<&Canvas>, x: f32, top: f32, w: f32) -> f32 {
        let mut y = top;
        let Some(dialog) = self.dialog.take() else { return 0.0 };
        let title = |app: &mut App, text: &str, y: &mut f32| {
            let t = app.ui.lines(text, font(17.0, 700), w - 36.0, 3, 23.0);
            if let Some(c) = c { t.draw(c, x, *y, WHITE) }
            *y += t.h + 14.0;
        };
        match &dialog {
            Dialog::Menu(t) => {
                if let Some(c) = c {
                    self.art(c, id("menu", &t.id), at(x, y, 54.0, 54.0), 16.0, &t.art, 1.0);
                    self.ui.cut(&t.title, font(14.0, 700), w - 102.0).draw(c, x + 66.0, y + 9.0, WHITE);
                    self.artist(c, t, x + 66.0, y + 28.0, w - 102.0, font(13.0, 400), DIM);
                }
                y += 72.0;
                for (label, act) in [("Play next".to_string(), Act::PlayNext), ("Add to queue".into(), Act::AddToQueue), ("Start radio".into(), Act::Radio), (format!("More from {}", t.artist), Act::MoreFrom), ("Not for me".into(), Act::NotForMe)] {
                    self.action(c, at(x, y, w, 41.0), &label, act);
                    y += 41.0;
                }
                y += 10.0;
                if let Some(c) = c {
                    c.draw_rect(at(x, y, w, 1.0), &fill(white(0.12)));
                    self.ui.text("Add to playlist", font(12.0, 700)).draw(c, x + 14.0, y + 14.0, DIM);
                }
                y += 36.0;
                let names: Vec<String> = self.lib.playlists.iter().map(|p| p.name.clone()).collect();
                for name in names { self.action(c, at(x, y, w, 41.0), &name, Act::AddTo(name.clone())); y += 41.0 }
                if !self.lib.playlists.is_empty() { y += 8.0 }
                self.type_box(c, at(x, y, w, 43.0), "New playlist");
                y += 53.0;
                if !self.typed.text.trim().is_empty() {
                    if let Some(c) = c { self.ui.pill(c, at(x, y, w, 37.0), "Create and add", true, Act::Create) }
                    y += 47.0;
                }
            }
            Dialog::Delete => {
                let name = self.open.clone().unwrap_or_default();
                title(self, &format!("Delete {name}?"), &mut y);
                if let Some(c) = c { self.ui.pill(c, at(x, y, w, 37.0), "Delete", true, Act::DeleteList) }
                y += 47.0;
            }
            Dialog::Rename(note) => {
                title(self, "Rename playlist", &mut y);
                self.type_box(c, at(x, y, w, 43.0), "Name");
                y += 53.0;
                if !note.is_empty() {
                    let t = self.ui.lines(note, font(13.0, 400), w, 2, 18.2);
                    if let Some(c) = c { t.draw(c, x, y, DIM) }
                    y += t.h + 10.0;
                }
                if let Some(c) = c { self.ui.pill(c, at(x, y, w, 37.0), "Rename", true, Act::Rename) }
                y += 47.0;
            }
            Dialog::Import { busy, note } => {
                title(self, "Add a playlist", &mut y);
                self.type_box(c, at(x, y, w, 43.0), "Name or link");
                y += 53.0;
                let t = self.ui.lines(note, font(13.0, 400), w, 4, 18.2);
                if let Some(c) = c { t.draw(c, x, y, DIM) }
                y += t.h + 10.0;
                if let Some(c) = c {
                    let r = at(x, y, w, 37.0);
                    faded(c, r.with_outset((4.0, 4.0)), if *busy { 0.6 } else { 1.0 }, || self.ui.pill(c, r, if *busy { "Importing…" } else if is_link(&self.typed.text) { "Import" } else { "Create" }, true, Act::Import));
                }
                y += 47.0;
            }
            Dialog::Settings => {
                title(self, "Settings", &mut y);
                if let Some(c) = c { self.switch(c, at(x, y, w, 44.0), "Show my songs on Discord", self.lib.discord, Act::DiscordOn) }
                y += 46.0;
                let t = self.ui.lines(self.discord_note(), font(13.0, 400), w, 2, 18.2);
                if let Some(c) = c {
                    t.draw(c, x, y, DIM);
                }
                y += t.h + 8.0;
                for (label, on, act) in [("Keep playing songs I might like", self.lib.autoplay, Act::Autoplay), ("Even out the volume", self.lib.even, Act::Even)] {
                    if let Some(c) = c { self.switch(c, at(x, y, w, 44.0), label, on, act) }
                    y += 46.0;
                }
                // These reach out to the sides, so their text lines up with the rest
                for (label, act) in [("Equalizer", Act::Equalizer), ("Save a backup", Act::Export), ("Restore a backup", Act::Restore)] {
                    if let Some(c) = c {
                        let tune = matches!(act, Act::Equalizer);
                        self.action(Some(c), at(x - 14.0, y, w + 28.0, 41.0), label, act);
                        if tune {
                            let name = self.ui.text(&format!("{}  ›", self.lib.equalizer.name()), LABEL);
                            name.draw(c, x + w - name.w, y + 11.0, DIM);
                        }
                    }
                    y += 41.0;
                }
                y += 12.0;
                if let Some((version, _)) = self.newer.clone() {
                    if let Some(c) = c { self.ui.pill(c, at(x, y, w, 37.0), &format!("Get Icetify {version}"), true, Act::Update) }
                    y += 47.0;
                }
                for (text, gap) in [(concat!("Icetify ", env!("CARGO_PKG_VERSION")), 10.0)] {
                    let t = self.ui.lines(text, font(13.0, 400), w, 2, 18.2);
                    if let Some(c) = c { t.draw(c, x, y, DIM) }
                    y += t.h + gap;
                }
            }
            Dialog::Equalizer => {
                title(self, "Equalizer", &mut y);
                let e = self.lib.equalizer.clone();
                if !eq::effect::works() {
                    let t = self.ui.lines("The equalizer needs Windows 10 version 1903 or newer.", font(13.0, 400), w, 2, 18.2);
                    if let Some(c) = c { t.draw(c, x, y, DIM) }
                    y += t.h + 10.0;
                } else {
                    if let Some(c) = c { self.switch(c, at(x, y, w, 44.0), "Use the equalizer", e.on, Act::EqualizerOn) }
                    y += 58.0;
                    let mut left = x;
                    let presets = eq::PRESETS.iter().enumerate().map(|(i, p)| (p.0, e.preset() == Some(i), Act::Preset(i)));
                    for (label, on, act) in presets.chain([("Custom", e.preset().is_none(), Act::Custom)]) {
                        let wide = self.ui.pill_width(label);
                        if left + wide > x + w && left > x { left = x; y += 45.0 }
                        if let Some(c) = c { self.ui.pill(c, at(left, y, wide, 37.0), label, on && e.on, act) }
                        left += wide + 8.0;
                    }
                    y += 57.0;
                    if let Some(c) = c {
                        let seen = self.ui.fade(id("tuned", 0), if e.on { 1.0 } else { 0.45 }, 0.2);
                        let (all, one) = (at(x, y, w, 190.0), w / 10.0);
                        faded(c, all.with_outset((12.0, 12.0)), seen, || for n in 0..10 { self.band(c, n, at(x + one * n as f32, y, one, 190.0)) });
                    }
                    y += 200.0;
                }
            }
        }
        self.dialog = Some(dialog);
        y - 10.0 - top
    }
    /// One band of the equalizer: up is louder, the middle changes nothing.
    fn band(&mut self, c: &Canvas, n: usize, r: Rect) {
        let i = id("band", n);
        let (db, held) = (self.lib.equalizer.bands[n], matches!(self.drag, Drag::Band(m, ..) if m == n));
        let shown = if held { db as f32 } else { self.ui.spring(id("db", n), db as f32, PRESS) };
        if held { self.ui.forget(id("db", n)) }
        let size = self.ui.spring(id("knob", n), if held { 10.0 } else if self.ui.over(i) { 9.0 } else { 7.5 }, POP);
        let (x, track) = (r.center_x(), at(r.center_x() - 2.5, r.top + 26.0, 5.0, r.height() - 52.0));
        let y = track.center_y() - shown / eq::LOUD as f32 * track.height() / 2.0;
        let label = if db == 0.0 { "0".into() } else { format!("{db:+}") };
        let t = self.ui.text(&label, font(12.0, 600));
        t.draw(c, x - t.w / 2.0, r.top, if db == 0.0 { DIM } else { WHITE });
        c.draw_rrect(round(track, 3.0), &fill(white(0.2)));
        c.draw_rrect(round(Rect::new(track.left, y.min(track.center_y()), track.right, y.max(track.center_y())), 3.0), &fill(ICE));
        c.draw_circle((x, y), size, &fill(WHITE));
        let t = self.ui.text(eq::NAMES[n], font(12.0, 400));
        t.draw(c, x - t.w / 2.0, r.bottom - t.h, DIM);
        self.ui.outline(c, i, r.with_inset((2.0, -2.0)), 10.0);
        self.ui.hit(r, i, Act::Band(n, track.top, track.height()), "");
    }
    fn switch(&mut self, c: &Canvas, r: Rect, label: &str, on: bool, act: Act) {
        let i = id("switch", label);
        let (over, t) = (self.ui.hover(i), self.ui.spring(id("switch", i), on as u8 as f32, PRESS));
        let lit = self.ui.fade(id("lit", i), on as u8 as f32, 0.2);
        self.ui.cut(label, font(15.0, 600), r.width() - 64.0).draw(c, r.left, r.top + 12.0, WHITE);
        let b = at(r.right - 48.0, r.center_y() - 14.0, 48.0, 28.0);
        c.draw_rrect(round(b, 14.0), &fill(blend(white(0.18 + 0.08 * over), ICE, lit)));
        c.draw_circle((b.left + 14.0 + 20.0 * t, b.center_y()), 10.0, &fill(blend(WHITE, INK, lit)));
        self.ui.outline(c, i, b, 14.0);
        self.ui.hit(r, i, act, "");
    }
    fn action(&mut self, c: Option<&Canvas>, r: Rect, label: &str, act: Act) {
        let Some(c) = c else { return };
        let i = id("action", label);
        let (over, s) = (self.ui.hover(i), self.ui.press(i, 0.97));
        scaled(c, s, r.center(), || {
            if over > 0.0 { c.draw_rrect(round(r, 14.0), &fill(white(0.1 * over))); }
            self.ui.cut(label, LABEL, r.width() - 28.0).draw(c, r.left + 14.0, r.top + 11.0, WHITE);
        });
        self.ui.outline(c, i, r.with_inset((2.0, 2.0)), 12.0);
        self.ui.hit(r, i, act, "");
    }
    fn type_box(&mut self, c: Option<&Canvas>, r: Rect, hint: &str) {
        let Some(c) = c else { return };
        c.draw_rrect(round(r, 14.0), &fill(white(0.1)));
        if self.ui.focus == TYPED {
            let mut p = fill(ICE);
            p.set_style(PaintStyle::Stroke).set_stroke_width(2.0);
            c.draw_rrect(round(r.with_outset((1.0, 1.0)), 15.0), &p);
        }
        self.ui.hit(r, TYPED, Act::Type, "");
        let mut f = std::mem::take(&mut self.typed);
        self.ui.field(c, &mut f, TYPED, at(r.left + 16.0, r.top, r.width() - 32.0, r.height()), BODY, hint);
        self.typed = f;
    }

    // ---- Floating things ----
    pub fn toasts(&mut self, c: &Canvas, w: f32, h: f32) {
        let on = self.toast.1 > self.ui.now;
        if on { self.ui.later(self.toast.1 - self.ui.now) }
        let seen = self.ui.fade_from(id("toast", 0), 0.0, on as u8 as f32, 0.25);
        let up = self.ui.spring(id("toast", 1), on as u8 as f32, POP);
        if seen <= 0.0 { return }
        let t = self.ui.cut(&self.toast.0.clone(), LABEL, w - 120.0);
        let r = at((w - t.w) / 2.0 - 20.0, h - 128.0 - 41.0 + 30.0 * (1.0 - up), t.w + 40.0, 41.0);
        faded(c, r.with_outset((8.0, 8.0)), seen, || scaled(c, mix(0.9, 1.0, up), r.center(), || {
            c.draw_rrect(round(r, 99.0), &fill(WHITE));
            t.draw(c, r.left + 20.0, r.top + (41.0 - t.h) / 2.0, INK);
        }));
    }
    pub fn captions(&mut self, c: &Canvas, w: f32) {
        let signs = [(Act::Minimize, "\u{E921}", "Minimize"), (Act::Maximize, if self.maximized { "\u{E923}" } else { "\u{E922}" }, if self.maximized { "Restore" } else { "Maximize" }), (Act::Quit, "\u{E8BB}", "Close")];
        for (n, (act, sign, tip)) in signs.into_iter().enumerate() {
            let r = at(w - 138.0 + 46.0 * n as f32, 0.0, 46.0, 34.0);
            let i = id("caption", n);
            let over = self.ui.over(i) as u8 as f32;
            let over = self.ui.fade(i, over, 0.12);
            if over > 0.0 { c.draw_rect(r, &fill(if n == 2 { Color4f { a: over, ..rgb(0xC42B1C) } } else { white(0.1 * over) })); }
            let t = self.ui.text(sign, font(10.0, 400).symbols());
            t.draw(c, r.left + (46.0 - t.w) / 2.0, r.top + (34.0 - t.h) / 2.0, white(if self.focused { 1.0 } else { 0.6 }));
            self.ui.hit(r, i, act, tip);
        }
    }
    pub fn tips(&mut self, c: &Canvas, w: f32, h: f32) {
        let Some(top) = self.ui.hot.first().copied().filter(|_| self.ui.down == 0) else { return };
        let Some(tip) = self.ui.hits.iter().find(|x| x.id == top).map(|x| x.tip).filter(|t| !t.is_empty()) else { return };
        let wait = self.ui.tip_since + 0.6 - self.ui.now;
        if wait > 60.0 { return }
        if wait > 0.0 { return self.ui.later(wait) }
        let seen = (-wait as f32 / 0.12).min(1.0);
        if seen < 1.0 { self.ui.busy = true } else if wait < -6.0 { return } else { self.ui.later(6.0 + wait) }
        let t = self.ui.text(tip, font(12.0, 400));
        let m = self.ui.mouse;
        let r = at((m.x + 2.0).min(w - t.w - 24.0), if m.y + 50.0 > h { m.y - 34.0 } else { m.y + 20.0 }, t.w + 16.0, 26.0);
        faded(c, r.with_outset((12.0, 12.0)), seen, || {
            glass::shadow(c, r, 8.0, 3.0, 12.0, 0.4);
            c.draw_rrect(round(r, 8.0), &fill(rgb(0x1B2236)));
            t.draw(c, r.left + 8.0, r.top + 5.0, white(0.9));
        });
    }
    pub fn snowing(&mut self, c: &Canvas, w: f32, h: f32, moving: bool) {
        let now = self.ui.now;
        if moving { self.snow.0 += ((now - self.snow.1) as f32).clamp(0.0, 0.1) }
        self.snow.1 = now;
        if self.flakes.is_empty() || self.ui.calm { return }
        for f in &self.flakes {
            let p = ((self.snow.0 + f.start) / f.long).fract();
            let i = (p * 4.0) as usize;
            let way = [0.0, 14.0, 0.0, -14.0, 0.0];
            let x = f.x * w + mix(way[i], way[i + 1], p * 4.0 - i as f32);
            c.draw_circle((x + f.size / 2.0, 1.05 * h * p - 10.0), f.size / 2.0, &fill(white(f.alpha)));
        }
        if moving { self.ui.later(0.033) }
    }
}
