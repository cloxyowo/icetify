//! The main screen: sidebar, song list, playing song with its queue, and the player bar.
use crate::{anim::*, app::*, glass::{self, across}, store::Track, taste::Mix, ui::*};
use skia_safe::{canvas::SrcRectConstraint, image_filters, Canvas, Color4f, Contains, FilterMode, Image, ImageInfo, MipmapMode, Paint, PaintCap, PaintStyle, Point, Rect,
    SamplingOptions, TileMode};
use std::{sync::Arc, time::Duration};

#[derive(Clone, Copy, PartialEq)]
enum Kind { List, Queue, Gone }
/// Where the playlists begin below their heading.
const LISTS: f32 = 32.0;
/// How round the rows in the sidebar are.
const ROW: f32 = 18.0;
const BOLD: Type = font(14.0, 700);
const SEMI: Type = font(14.0, 600);
const SMALL: Type = font(13.0, 400);
const TIME: Type = font(12.0, 400).digits();
fn sharp() -> SamplingOptions { SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear) }
fn place() -> [(f32, Color4f); 2] { [(0.0, rgb(0x4FA8E8)), (1.0, rgb(0x7B5CE0))] }
pub fn clock(s: f64) -> String { let s = s.max(0.0) as u64; format!("{}:{:02}", s / 60, s % 60) }
fn hour() -> u16 { unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour }
/// Four different covers from a mix.
fn covers_of(m: &Mix) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for t in &m.tracks { if !t.art.is_empty() && !all.contains(&t.art) { all.push(t.art.clone()) } if all.len() == 4 { break } }
    all
}
fn songs(n: usize) -> String { format!("{n} {}", if n == 1 { "song" } else { "songs" }) }

/// One set of equalizer bars.
#[derive(Clone)]
pub struct Beat { x: f32, y: f32, seen: f32, alive: f32 }
impl Beat {
    pub fn draw(&self, c: &Canvas, now: f64) {
        for (i, ms) in [0.42, 0.3, 0.52].into_iter().enumerate() {
            let beat = 0.625 - 0.375 * (std::f64::consts::PI * now / ms).cos() as f32;
            let tall = 24.0 * if self.alive < 0.0 { 0.7 } else { mix(0.25, beat, self.alive) };
            c.draw_rrect(round(at(self.x + 8.0 * i as f32, self.y - tall, 4.0, tall), 2.0), &fill(Color4f { a: self.seen, ..ICE }));
        }
    }
}

/// A title that is too long for its place.
pub struct Title { text: std::rc::Rc<Text>, r: Rect, since: f64, hovered: Option<f64> }
impl Title {
    fn hidden(&self) -> f32 { self.text.w - self.r.width() }
    fn long(&self) -> f64 { 6.0 + self.hidden() as f64 / 25.0 }
    /// Seconds until it moves again, zero while it moves, nothing when it stays.
    fn wait(&self, now: f64) -> Option<f64> {
        if self.hidden() <= 2.0 { return None }
        let t = match self.hovered { Some(at) => now - at - 0.2, None => now - self.since - 1.5 };
        if t < 0.0 { Some(-t) } else if self.hovered.is_some() || t < self.long() * 2.0 { Some(0.0) } else { None }
    }
    fn moves(&self, now: f64) -> bool { self.wait(now) == Some(0.0) }
    fn draw(&self, c: &Canvas, now: f64) {
        let mut shift = 0.0;
        if self.moves(now) {
            let t = match self.hovered { Some(at) => now - at - 0.2, None => now - self.since - 1.5 };
            let part = (t % self.long() / self.long()) as f32;
            shift = self.hidden() * smooth((if (t / self.long()) as u64 % 2 == 1 { 1.0 - part } else { part } - 0.12) / 0.76);
        }
        let n = c.save();
        c.clip_rect(self.r.with_outset((0.0, 4.0)), None, true);
        self.text.draw(c, self.r.left - shift, self.r.top, white(((now - self.since) as f32 / 0.3).clamp(0.0, 1.0)));
        c.restore_to_count(n);
    }
}

impl App {
    pub fn draw(&mut self, c: &Canvas, w: f32, h: f32) {
        let now = self.ui.now;
        self.carry(); // needs the areas of the last picture
        self.ui.begin(now, w, h);
        self.images.now = now;
        if matches!(self.drag, Drag::Lift(l) if l.live) { self.ui.busy = true }
        self.beats.clear(); self.moving.clear(); self.lit = None;
        self.bar_top = if self.current().is_some() { h - 110.0 } else { h };
        self.sync();
        self.sync_cover(self.cover_px());
        let moving = self.focused && !self.hidden;
        self.aurora.step(&mut self.ui, moving, self.lib.festive);
        self.aurora.draw(c, w, h);

        let all = at(0.0, 0.0, w, h);
        let seen = self.ui.fade(id("shell", 0), !self.full as u8 as f32, if self.full { 0.2 } else { 0.3 });
        let size = if self.ui.calm { 1.0 } else { mix(0.94, 1.0, self.ui.fade(id("shell", 1), !self.full as u8 as f32, 0.45)) };
        if seen > 0.0 { faded(c, all, seen, || scaled(c, size, all.center(), || self.shell(c, w, h))) }
        if self.full { self.ui.hits.clear(); self.ui.areas.clear() }
        if self.full || self.closing.is_some() { self.player(c, w, h) }
        self.snowing(c, w, h, moving);
        self.sheet(c, w, h);
        self.toasts(c, w, h);
        self.captions(c, w);
        self.tips(c, w, h);
    }

    fn shell(&mut self, c: &Canvas, w: f32, h: f32) {
        let (narrow, on) = (w <= 1120.0, self.current().is_some());
        let (nav, side) = if narrow { (196.0, 270.0) } else { (216.0, 316.0) };
        let there = if self.ui.calm { on as u8 as f32 } else { self.ui.fade(id("aside", 0), on as u8 as f32, 0.5) };
        let x = 14.0 + nav + 14.0;
        let main = at(x, 0.0, w - 28.0 - side * there - x, h);

        let t = self.ui.run(self.boot, SLIDE);
        let r = at(14.0 - 40.0 * (1.0 - t), 40.0, nav, h - 54.0);
        faded(c, r.with_outset((60.0, 60.0)), t.min(1.0), || self.nav(c, r));
        let t = self.ui.run(self.boot + 0.08, SLIDE);
        faded(c, at(0.0, 0.0, w, h), t.min(1.0), || {
            let n = c.save();
            c.translate((0.0, 30.0 * (1.0 - t)));
            self.browse(c, main, h, on);
            self.searchbar(c, main);
            c.restore_to_count(n);
        });

        let seen = self.ui.fade(id("aside", 1), on as u8 as f32, 0.3);
        let slid = self.ui.spring(id("aside", 2), on as u8 as f32, SLIDE);
        if seen <= 0.0 { return }
        let r = at(w - 14.0 - side + 60.0 * (1.0 - slid), 40.0, side, h - 164.0);
        faded(c, r.with_outset((90.0, 90.0)), seen, || self.aside(c, r, h));
        let r = at(x, h - 110.0 + 130.0 * (1.0 - slid), w - 14.0 - x, 96.0);
        // Glass has to see what lies below, so it fades on its own
        let under = self.tops.0 + self.tracks.total() > r.top || self.tracks.all.is_empty();
        self.ui.glass.blur(c, r, 32.0, if under { glass::Look::Bent } else { glass::Look::Clear }, seen);
        faded(c, r.with_outset((90.0, 90.0)), seen, || self.footer(c, r, narrow));
    }

    // ---- Sidebar ----
    fn nav(&mut self, c: &Canvas, r: Rect) {
        self.ui.glass.pane(c, r, 28.0);
        self.ui.wall(r);
        self.brand(c, r.left + 18.0, 59.5);
        let newer = self.newer.as_ref().map(|n| n.0.clone());
        self.tabs(c, at(r.left + 14.0, 106.0, r.width() - 28.0, 176.0));
        let area = at(r.left + 14.0, 298.0, r.width() - 28.0, r.bottom - 65.0 - 298.0 - if newer.is_some() { 42.0 } else { 0.0 });
        let long = LISTS + self.lists.total();
        let mut places = std::mem::take(&mut self.places);
        self.ui.busy |= places.step(long - area.height(), self.ui.now, self.ui.calm);
        let (w, y) = (area.width() - if places.max > 0.0 { 8.0 } else { 0.0 }, area.top - places.pos);
        self.places = places;
        let n = c.save();
        c.clip_rect(area, None, true);
        self.ui.clip = area;
        self.ui.areas.push((area, Area::Places));

        let searching = self.searching();
        let lists = std::mem::replace(&mut self.lists, Rows::new(52.0));
        let target = if searching || self.tab != Tab::Playlist { None } else { lists.all.iter().find(|p| Some(&p.item) == self.open.as_ref()).map(|p| (y + LISTS + p.y, 52.0)) };
        // Below the covers, or it would smear them along its rim
        if let Some((r, seen)) = self.drop(1, area.left, w, target, y) { self.ui.glass.drop(c, r, ROW, seen) }
        self.ui.text("Playlists", font(12.0, 700)).draw(c, area.left + 12.0, y + 8.0, DIM);
        self.ui.button(c, id("plus", 0), Icon::Plus, area.left + w - 22.0, y + 15.0, 32.0, 20.0, (DIM, WHITE), Act::ImportDialog, "New playlist or import");
        if lists.all.is_empty() { self.ui.cut("Press + to add one", font(13.0, 400), w - 24.0).draw(c, area.left + 12.0, y + 38.0, white(0.45)) }
        let (now, calm) = (self.ui.now, self.ui.calm);
        for (name, p) in lists.leaving.iter().map(|l| (&l.0, Pose { y: l.1, ..leaving(l.2, now) })).chain(lists.all.iter().map(|l| (&l.item, l.pose(now, calm)))) {
            self.ui.busy |= p.busy;
            let r = at(area.left, y + LISTS + p.y, w, 52.0);
            if r.bottom < area.top || r.top > area.bottom { continue }
            let (cover, count) = self.list(name).map(|l| (l.cover().to_string(), songs(l.tracks.len()))).unwrap_or_default();
            let on = !searching && self.tab == Tab::Playlist && self.open.as_ref() == Some(name);
            faded(c, r, p.alpha, || scaled(c, p.scale, r.center(), || self.tab_button(c, r, on, Act::OpenList(name.clone()), |app, color| {
                app.art(c, id("list", name), at(r.left + 7.0, r.top + 6.0, 40.0, 40.0), 13.0, &cover, 1.0);
                app.ui.cut(name, SEMI, r.width() - 69.0).draw(c, r.left + 59.0, r.top + 8.5, color);
                app.ui.text(&count, font(12.0, 400)).draw(c, r.left + 59.0, r.top + 27.5, DIM);
            })));
        }
        self.lists = lists;
        self.lists.gone(self.ui.now);
        c.restore_to_count(n);
        self.thumb(c, Area::Places, area);
        self.ui.clip = at(0.0, 0.0, 9999.0, 9999.0);
        let r = at(area.left, r.bottom - 56.0, area.width(), 42.0);
        self.tab_button(c, r, false, Act::Settings, |app, color| {
            app.ui.icon(c, Icon::Gear, r.left + 24.0, r.top + 21.0, 20.0, color);
            app.ui.text("Settings", SEMI).draw(c, r.left + 46.0, r.top + 11.5, color);
        });
        if let Some(version) = newer {
            let r = r.with_offset((0.0, -42.0));
            self.tab_button(c, r, false, Act::Update, |app, _| {
                app.ui.icon(c, Icon::Get, r.left + 24.0, r.top + 21.0, 20.0, ICE);
                app.ui.cut(&format!("Get {version}"), SEMI, r.width() - 56.0).draw(c, r.left + 46.0, r.top + 11.5, ICE);
            });
        }
    }
    fn tab_button(&mut self, c: &Canvas, r: Rect, on: bool, act: Act, draw: impl FnOnce(&mut App, Color4f)) {
        let i = id("tab", format!("{act:?}"));
        let (over, s, lit) = (self.ui.hover(i), self.ui.press(i, 0.92), self.ui.fade(id("lit", i), on as u8 as f32, 0.25));
        scaled(c, s, r.center(), || {
            if over > 0.0 { c.draw_rrect(round(r, ROW), &fill(white(0.07 * over * (1.0 - lit)))); }
            draw(self, blend(DIM, WHITE, over.max(lit)));
        });
        self.ui.outline(c, i, r.with_inset((2.0, 2.0)), ROW - 2.0);
        self.ui.hit(r, i, act, "");
    }
    /// Where the drop of glass for the chosen row is, and how much of it shows. There is one for the tabs and one for the playlists.
    /// The edge that leads the way is quicker, so it stretches while it travels.
    fn drop(&mut self, n: usize, x: f32, w: f32, target: Option<(f32, f32)>, scroll: f32) -> Option<(Rect, f32)> {
        let seen = self.ui.fade(id("drop", n * 3), target.is_some() as u8 as f32, 0.25);
        let (a, b) = (id("drop", n * 3 + 1), id("drop", n * 3 + 2));
        let Some((top, tall)) = target.map(|t| (t.0 - scroll, t.1)) else { self.ui.forget(a); self.ui.forget(b); return None };
        if self.dropped[n].0 != top { self.dropped[n] = (top, top > self.dropped[n].0) }
        let downwards = self.dropped[n].1;
        let (y1, y2) = (self.ui.spring(a, top, if downwards { SLOW } else { FAST }), self.ui.spring(b, top + tall, if downwards { FAST } else { SLOW }));
        Some((at(x, scroll + y1, w, (y2 - y1).max(20.0)), seen))
    }
    fn tabs(&mut self, c: &Canvas, r: Rect) {
        const TABS: [(Tab, Icon); 4] = [(Tab::Home, Icon::Home), (Tab::Browse, Icon::Compass), (Tab::Favorites, Icon::Heart), (Tab::Recent, Icon::Clock)];
        let tab = if self.tab == Tab::Mix { Tab::Home } else { self.tab };
        let on = if self.searching() { None } else { TABS.iter().position(|t| t.0 == tab) };
        let tall = r.height() / TABS.len() as f32;
        let drop = self.drop(0, r.left, r.width(), on.map(|i| (r.top + tall * i as f32, tall)), r.top);
        for (i, (tab, icon)) in TABS.into_iter().enumerate() {
            let r = at(r.left, r.top + tall * i as f32, r.width(), tall);
            self.tab_button(c, r, on == Some(i), Act::Go(tab), |app, color| {
                app.ui.icon(c, icon, r.left + 24.0, r.center_y(), 20.0, color);
                app.ui.text(tab.name(), SEMI).draw(c, r.left + 46.0, r.center_y() - 9.5, color);
            });
        }
        if let Some((r, seen)) = drop { self.ui.glass.drop(c, r, ROW, seen) }
    }
    fn brand(&mut self, c: &Canvas, x: f32, y: f32) {
        let i = id("logo", 0);
        let (over, held) = (self.ui.over(i), self.ui.held(i));
        let turn = self.ui.spring(id("logo", 1), if held { 14.0 } else if over { -10.0 } else { 0.0 }, POP);
        let size = self.ui.spring(id("logo", 2), if held { 0.9 } else if over { 1.12 } else { 1.0 }, POP);
        let t = self.ui.run(self.boot + 0.25, ART);
        let k = self.ui.scale;
        if self.logo.as_ref().map(|l| l.0) != Some(k.to_bits()) {
            // Painted once with its glow, then reused
            let image = c.new_surface(&ImageInfo::new_n32_premul(((74.0 * k) as i32, (74.0 * k) as i32), None), None).map(|mut s| {
                let mut p = Paint::default();
                p.set_image_filter(image_filters::drop_shadow((0.0, 3.0), (8.0, 8.0), Color4f { a: 0.45, ..ICE }, None, None, None));
                let c = s.canvas();
                c.scale((k, k)).save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&p));
                glass::logo(c, at(20.0, 20.3, 34.0, 33.3));
                c.restore();
                s.image_snapshot()
            });
            self.logo = image.map(|i| (k.to_bits(), i));
        }
        if let Some((_, image)) = &self.logo {
            let n = c.save();
            let s = size * t;
            c.translate((x + 17.0, y + 17.0)).rotate(turn - 120.0 * (1.0 - t), None).scale((s, s));
            c.draw_image_rect_with_sampling_options(image, None, at(-37.0, -37.0, 74.0, 74.0), sharp(), &Paint::default());
            c.restore_to_count(n);
        }
        let text = self.ui.text(if self.lib.festive { "Icetify 🎄" } else { "Icetify" }, font(28.0, 900).spaced(-1.0).black());
        text.draw(c, x + 42.0, y - 1.5, WHITE);
        self.ui.hit(at(x, y - 1.5, 42.0 + text.w, 37.0), i, Act::Logo, "");
    }

    // ---- Songs ----
    fn browse(&mut self, c: &Canvas, m: Rect, h: f32, playing: bool) {
        let (w, now) = (m.width() - 10.0 - if self.view.max > 0.5 { 8.0 } else { 0.0 }, self.ui.now);
        let browsing = self.browsing();
        let open = self.ui.fade(id("chips", 0), (self.tab == Tab::Browse && !self.searching()) as u8 as f32, 0.35);
        let (chips, tall) = self.chip_places(w);
        let home = self.tab == Tab::Home && !self.searching();
        let head = if home { self.home_height(w) } else if browsing { 0.0 } else { self.hero_height(w) };
        let empty = self.tracks.all.is_empty();
        let note = if !empty { 0.0 } else if browsing && self.status == Status::Loading { 630.0 } else if browsing && self.status == Status::Offline { 190.0 } else { 139.0 };
        let long = 104.0 + tall * open + head + self.tracks.total() + note + if playing { 128.0 } else { 24.0 };
        let mut view = std::mem::take(&mut self.view);
        self.ui.busy |= view.step(long - h, now, self.ui.calm);
        let top = 104.0 - view.pos;
        self.view = view;
        let area = at(m.left, 0.0, m.width(), h);
        self.ui.clip = at(m.left, 40.0, m.width(), h - 40.0);
        self.ui.areas.push((area, Area::View));
        masked(c, area.with_outset((6.0, 0.0)), &[(28.0, 0.0), (66.0, 1.0)], || {
            if open > 0.0 {
                let r = at(m.left, top, w, tall * open);
                let n = c.save();
                if open < 1.0 { c.clip_rect(r.with_outset((4.0, 0.0)), None, true); }
                faded(c, r, open, || for (i, p) in chips.iter().enumerate() {
                    let r = p.with_offset((m.left, top));
                    if open > 0.99 || self.genre == i { self.ui.pill(c, r, GENRES[i], self.genre == i, Act::Genre(i)) }
                    else { self.ui.pill(c, r, GENRES[i], false, Act::Genre(i)) }
                });
                c.restore_to_count(n);
                if open < 0.5 { self.ui.hits.retain(|h| !matches!(h.act, Act::Genre(_))) }
            }
            let mut y = top + tall * open;
            if home { self.home(c, m.left, y, w) } else if head > 0.0 { self.hero(c, m.left, y, w) }
            y += head;
            self.tops.0 = y;
            let held = match self.drag { Drag::Lift(l) if l.live && !l.queue => Some(l), _ => None };
            let rows = std::mem::replace(&mut self.tracks, Rows::new(70.0));
            let current = self.current().map(|t| t.id.clone());
            for (t, y0, since) in &rows.leaving { let p = leaving(*since, now); self.row(c, t, m.left, y + y0, w, p, false, Kind::Gone, 0) }
            for (i, row) in rows.all.iter().enumerate() {
                if held.is_some_and(|l| l.at == i) { continue }
                let far = (y + row.y > h + 90.0 || y + row.y < -160.0) && { let p = row.pose(now, true); !p.busy };
                if far && (y + row.y > h + 900.0 || y + row.y < -900.0) { continue }
                let p = row.pose(now, self.ui.calm);
                if y + p.y > h || y + p.y < -70.0 { continue }
                self.row(c, &row.item, m.left, y + p.y, w, p, current.as_ref() == Some(&row.item.id), Kind::List, i);
            }
            if let Some((l, row)) = held.and_then(|l| Some((l, rows.all.get(l.at)?))) { self.held_row(c, &row.item, m.left, w, current.as_ref() == Some(&row.item.id), Kind::List, l) }
            self.tracks = rows;
            self.tracks.gone(now);
            if empty { self.note(c, m.left, y, w, browsing) }
            self.thumb(c, Area::View, area);
        });
        self.ui.clip = at(0.0, 0.0, 9999.0, 9999.0);
    }
    fn chip_places(&mut self, w: f32) -> (Vec<Rect>, f32) {
        let (mut x, mut y, mut out) = (2.0, 0.0, vec![]);
        for g in GENRES {
            let wide = self.ui.pill_width(g);
            if x + wide > w - 2.0 && x > 2.0 { x = 2.0; y += 49.0 }
            out.push(at(x, y + 2.0, wide, 37.0));
            x += wide + 8.0;
        }
        (out, y + 47.0)
    }
    /// Cards in the home page's row of mixes: how wide one is, and how wide all are together.
    fn cards(&self, w: f32) -> (f32, f32) {
        let fit = ((w - 4.0 + 14.0) / (156.0 + 14.0)).floor().max(2.0);
        let wide = (w - 4.0 - 14.0 * (fit - 1.0)) / fit;
        (wide, (wide + 14.0) * self.taste.home.mixes.len() as f32 - 14.0)
    }
    fn home_height(&self, w: f32) -> f32 { 74.0 + if self.unknown() { 0.0 } else { 38.0 + self.cards(w).0 + 26.0 } + 50.0 }
    /// Greeting, mixes and the heading above the picked songs.
    fn home(&mut self, c: &Canvas, x: f32, y: f32, w: f32) {
        let new = self.unknown();
        let hello = match hour() { 5..=11 => "Good morning", 12..=17 => "Good afternoon", _ => "Good evening" };
        self.ui.text(hello, font(34.0, 800).spaced(-0.8)).draw(c, x + 2.0, y, WHITE);
        let note = if !new { "Picked for you from what you play and love" } else if self.lib.favorites.is_empty() && self.lib.recent.len() < 3 { "Play and heart some songs, and this page fills up with what you like" } else { "Getting your mixes ready" };
        self.ui.cut(note, font(14.0, 400), w - 4.0).draw(c, x + 3.0, y + 44.0, DIM);
        let mut y = y + 74.0;
        let title = |app: &mut App, text: &str, y: f32| app.ui.text(text, font(19.0, 700).spaced(-0.2)).draw(c, x + 2.0, y + 6.0, WHITE);
        if !new {
            title(self, "Made for you", y);
            let (wide, long) = self.cards(w);
            let mut shelf = std::mem::take(&mut self.shelf);
            self.ui.busy |= shelf.step(long - w + 4.0, self.ui.now, self.ui.calm);
            let (pos, max) = (shelf.pos, shelf.max);
            self.shelf = shelf;
            if max > 0.0 {
                let page = ((w + 10.0) / (wide + 14.0)).floor().max(1.0) * (wide + 14.0);
                for (i, (icon, by, on, tip)) in [(Icon::Left, -page, pos > 1.0, "Back"), (Icon::Right, page, pos < max - 1.0, "More mixes")].into_iter().enumerate() {
                    let color = if on { (DIM, WHITE) } else { (white(0.2), white(0.2)) };
                    self.ui.button(c, id("shelf", i), icon, x + w - 58.0 + 38.0 * i as f32, y + 18.0, 34.0, 24.0, color, Act::Shelf(by), tip);
                }
            }
            y += 38.0;
            let (row, clip) = (at(x, y, w, wide), self.ui.clip);
            let n = c.save();
            c.clip_rect(row.with_outset((2.0, 14.0)), None, true);
            if self.ui.clip.intersect(row) {
                let mixes = std::mem::take(&mut self.taste.home.mixes);
                for (i, m) in mixes.iter().enumerate() {
                    let r = at(x + 2.0 + (wide + 14.0) * i as f32 - pos, y, wide, wide);
                    if r.right > row.left && r.left < row.right { self.card(c, r, i, m) }
                }
                self.taste.home.mixes = mixes;
            }
            c.restore_to_count(n);
            self.ui.clip = clip;
            y += wide + 26.0;
        }
        title(self, if new { "Popular right now" } else { "You might like" }, y);
        if !self.tracks.all.is_empty() {
            let wide = self.ui.pill_width("Play all");
            self.ui.pill(c, at(x + w - wide - 4.0, y, wide, 37.0), "Play all", false, Act::PlayAll);
        }
    }
    /// A mix: its covers behind a strip of glass with its name.
    fn card(&mut self, c: &Canvas, r: Rect, i: usize, m: &Mix) {
        let key = id("card", &m.name);
        let t = self.ui.run(self.head_at + 0.05 * i as f64, SLIDE);
        let (over, s) = (self.ui.hover(key), self.ui.press(key, 0.96));
        self.ui.hit(r, key, Act::OpenMix(i), "");
        faded(c, r, t.min(1.0), || scaled(c, s * mix(0.92, 1.0, t), r.center(), || {
            self.collage(c, key, r, 26.0, &covers_of(m));
            let strip = at(r.left + 7.0, r.bottom - 57.0, r.width() - 14.0, 50.0);
            self.ui.glass.blur(c, strip, 20.0, glass::Look::Card, 1.0);
            c.draw_rrect(round(strip, 20.0), &fill(Color4f { a: 0.5, ..COAL }));
            self.ui.glass.sheen(c, strip, 20.0, 12.0, 0.9);
            self.ui.cut(&m.name, BOLD, strip.width() - 24.0).draw(c, strip.left + 12.0, strip.top + 8.0, WHITE);
            self.ui.cut(&m.note, font(12.0, 400), strip.width() - 24.0).draw(c, strip.left + 12.0, strip.top + 26.0, DIM);
            self.ui.glass.sheen(c, r, 26.0, 16.0, 0.5 + 0.4 * over);
        }));
        self.ui.outline(c, key, r.with_inset((2.0, 2.0)), 24.0);
        let (near, p) = (self.ui.fade(id("near", key), (self.ui.over(key) || self.ui.focused(id("cardplay", key))) as u8 as f32, 0.2), Point::new(r.right - 28.0, r.top + 28.0));
        if near > 0.0 { c.draw_circle(p, 18.0, &fill(white(near))); }
        self.ui.button(c, id("cardplay", key), Icon::Play, p.x, p.y, 36.0, 22.0, (Color4f { a: near, ..INK }, Color4f { a: near, ..INK }), Act::PlayMix(i), "Play");
    }
    /// Up to four covers in one square.
    fn collage(&mut self, c: &Canvas, key: u64, r: Rect, radius: f32, urls: &[String]) {
        if urls.len() < 4 { let url = urls.first().cloned().unwrap_or_default(); return self.art_px(c, key, r, radius, &url, 1.0, self.cover_px()) }
        let n = c.save();
        c.clip_rrect(round(r, radius), None, true);
        let half = r.width() / 2.0;
        for (i, url) in urls.iter().take(4).enumerate() {
            self.art_px(c, id("part", (key, i)), at(r.left + half * (i % 2) as f32, r.top + half * (i / 2) as f32, half + 0.5, half + 0.5), 0.0, url, 1.0, 200)
        }
        c.restore_to_count(n);
    }
    fn hero_title(&mut self, w: f32) -> std::rc::Rc<Text> {
        let name = if matches!(self.tab, Tab::Playlist | Tab::Mix) { self.open.clone().unwrap_or_default() } else { self.tab.name().into() };
        self.ui.lines(&name, font(34.0, 800).spaced(-0.8), w - 186.0, 2, 42.5)
    }
    fn hero_buttons(&mut self) -> Vec<(&'static str, Act)> {
        let mut out = vec![];
        if !self.tracks.all.is_empty() { out.push(("Play", Act::PlayAll)); out.push(("Shuffle", Act::ShuffleAll)) }
        if self.tab == Tab::Mix { out.push(("Save", Act::KeepMix)) }
        out
    }
    fn hero_height(&mut self, w: f32) -> f32 {
        let text = self.hero_title(w).h + 37.0 + if self.hero_buttons().is_empty() && self.tab != Tab::Playlist { 0.0 } else { 37.0 };
        28.0 + text.max(148.0)
    }
    /// Large cover, name and buttons above favorites, recent songs and playlists.
    fn hero(&mut self, c: &Canvas, x: f32, y: f32, w: f32) {
        let end = y + self.hero_height(w) - 22.0;
        let r = at(x + 8.0, end - 148.0, 148.0, 148.0);
        let t = self.ui.run(self.head_at, ART);
        let n = c.save();
        c.translate(r.center()).rotate(-4.0 * (1.0 - t), None).scale((mix(0.8, 1.0, t), mix(0.8, 1.0, t))).translate(-r.center());
        faded(c, r.with_outset((60.0, 60.0)), t.min(1.0), || {
            glass::shadow(c, r, 28.0, 20.0, 44.0, 0.4);
            if self.tab == Tab::Mix { let arts = self.mix().map(covers_of).unwrap_or_default(); return self.collage(c, id("mix", &self.open), r, 28.0, &arts) }
            let cover = if self.tab == Tab::Playlist { self.open.clone().and_then(|n| self.list(&n).map(|p| p.cover().to_string())).unwrap_or_default() } else { String::new() };
            self.art_px(c, id("hero", &cover), r, 28.0, &cover, 1.0, self.cover_px());
            if self.tab != Tab::Playlist { self.ui.icon(c, if self.tab == Tab::Favorites { Icon::Heart } else { Icon::Clock }, r.center_x(), r.center_y(), 64.0, WHITE) }
        });
        c.restore_to_count(n);
        let t = self.ui.run(self.head_at + 0.06, SLIDE);
        let (title, buttons) = (self.hero_title(w), self.hero_buttons());
        let words = songs(self.tracks.all.len());
        let words = match self.mix() { Some(m) if self.tab == Tab::Mix => format!("{}  ·  {words}", m.note), _ => words };
        let count = self.ui.cut(&words, font(14.0, 400), w - 186.0);
        let mut y = end - title.h - 37.0 - if buttons.is_empty() && self.tab != Tab::Playlist { 0.0 } else { 37.0 };
        faded(c, at(x, y - 10.0, w, 200.0), t.min(1.0), || {
            let mut x = r.right + 22.0 - 24.0 * (1.0 - t);
            title.draw(c, x, y, WHITE);
            y += title.h + 4.0;
            count.draw(c, x, y, DIM);
            y += 33.0;
            for (label, act) in buttons {
                let wide = self.ui.pill_width(label);
                self.ui.pill(c, at(x, y, wide, 37.0), label, label == "Play", act);
                x += wide + 8.0;
            }
            if self.tab == Tab::Playlist {
                self.ui.button(c, id("pencil", 0), Icon::Pencil, x + 18.5, y + 18.5, 37.0, 20.0, (DIM, WHITE), Act::RenameDialog, "Rename playlist");
                self.ui.button(c, id("trash", 0), Icon::Trash, x + 59.5, y + 18.5, 37.0, 20.0, (DIM, WHITE), Act::DeleteDialog, "Delete playlist");
            }
        });
    }
    /// The song that is being moved, on top of the others and under the mouse.
    #[allow(clippy::too_many_arguments)]
    fn held_row(&mut self, c: &Canvas, t: &Arc<Track>, x: f32, w: f32, on: bool, kind: Kind, l: Lift) {
        let r = at(x, self.ui.mouse.y - l.grab, w, 70.0);
        glass::shadow(c, r, 22.0, 10.0, 30.0, 0.45);
        c.draw_rrect(round(r, 22.0), &fill(Color4f::new(38.0 / 255.0, 48.0 / 255.0, 76.0 / 255.0, 0.96)));
        self.row(c, t, x, r.top, w, Pose { y: 0.0, scale: 1.015, alpha: 1.0, busy: false }, on, kind, l.at);
    }
    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, c: &Canvas, t: &Arc<Track>, x: f32, y: f32, w: f32, p: Pose, on: bool, kind: Kind, n: usize) {
        self.ui.busy |= p.busy;
        if p.alpha <= 0.0 { return }
        let r = at(x, y, w, 70.0);
        let key = (kind == Kind::Queue, n, t.id.as_str());
        let i = id("row", key);
        let (over, lit, s) = (self.ui.hover(i), self.ui.fade(id("on", key), on as u8 as f32, 0.25), self.ui.press(i, 0.985));
        // The row itself first, so its buttons lie on top
        let act = match kind { Kind::List => Act::Row(n), Kind::Queue => Act::QueueRow(n), Kind::Gone => Act::None };
        if kind != Kind::Gone { self.ui.hit(r, i, act, "") }
        faded(c, r, p.alpha, || scaled(c, s * p.scale, r.center(), || {
            let back = mix(0.08 * over, 0.14, lit);
            if back > 0.0 { c.draw_rrect(round(r, 22.0), &fill(white(back))); }
            let zoom = self.ui.spring(id("zoom", key), if self.ui.over(i) { 1.08 } else { 1.0 }, SLIDE);
            let cover = at(x + 8.0, y + 8.0, 54.0, 54.0);
            self.art(c, i, cover, 16.0, &t.art, zoom);
            if lit > 0.0 { self.bars(c, cover, lit, p.alpha >= 1.0 && s * p.scale == 1.0, kind) }
            let mut right = x + w - 8.0;
            let quiet = (DIM, WHITE);
            let close = (Icon::Close, 20.0, quiet);
            let mut icons: Vec<((Icon, f32, (Color4f, Color4f)), Act, &'static str)> = vec![];
            match kind {
                Kind::Queue => icons.push((close, Act::Dequeue(n), "Remove from queue")),
                _ => {
                    icons.push(((Icon::More, 20.0, quiet), Act::Menu(t.clone()), "More options"));
                    if self.tab == Tab::Playlist && !self.searching() { icons.push((close, Act::Unlist(t.id.clone()), "Remove from playlist")) }
                }
            }
            // Only the dots and the hearts of favorites are always there, the rest appears under the mouse
            let near = self.ui.over(i) || (0..2).any(|j| self.ui.focused(id("rowicon", (i, j)))) || self.ui.focused(id("heart", key));
            let near = self.ui.fade(id("near", key), near as u8 as f32, 0.2);
            for (j, ((icon, size, colors), act, tip)) in icons.into_iter().enumerate() {
                let shown = if icon == Icon::Close { near } else { 1.0 };
                let colors = (Color4f { a: colors.0.a * shown, ..colors.0 }, Color4f { a: colors.1.a * shown, ..colors.1 });
                self.ui.button(c, id("rowicon", (i, j)), icon, right - 19.0, y + 35.0, 38.0, size, colors, if kind == Kind::Gone { Act::None } else { act }, tip);
                right -= 50.0;
                if j == 0 && kind != Kind::Queue { self.heart(c, id("heart", key), t, right - 19.0, y + 35.0, near); right -= 50.0 }
            }
            let wide = right - x - 74.0;
            self.ui.cut(&t.title, BOLD, wide).draw(c, x + 74.0, y + 17.0, blend(WHITE, ICE, lit));
            self.artist(c, t, x + 74.0, y + 36.0, wide, SMALL, DIM);
        }));
        self.ui.outline(c, i, r.with_inset((3.0, 3.0)), 19.0);
    }
    /// `shown` is how visible the heart is while the song is not a favorite.
    #[allow(clippy::too_many_arguments)]
    pub fn heart(&mut self, c: &Canvas, i: u64, t: &Arc<Track>, x: f32, y: f32, shown: f32) {
        let on = self.liked(&t.id);
        let lit = self.ui.fade(id("lit", i), on as u8 as f32, 0.25);
        let since = (self.ui.now - self.beat.1) as f32;
        let grown = if self.beat.0 != t.id || !on || self.ui.calm || since > 2.0 { 1.0 } else {
            let back = Spring(0.35, 400.0);
            if since < 0.11 + back.seconds() { self.ui.busy = true }
            if since < 0.11 { 1.0 + 0.45 * since / 0.11 } else { 1.0 + 0.45 * (1.0 - back.at(since - 0.11)) }
        };
        let colors = (blend(white(0.35 * shown), PINK, lit), blend(white(0.7 * shown), PINK, lit));
        let tip = if on { "Remove from favorites" } else { "Add to favorites" };
        scaled(c, grown, Point::new(x, y), || self.ui.button(c, i, Icon::Heart, x, y, 38.0, 20.0, colors, Act::Heart(t.clone()), tip));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn artist(&mut self, c: &Canvas, t: &Track, x: f32, y: f32, w: f32, size: Type, color: Color4f) {
        let mut x0 = x;
        if t.explicit {
            let e = self.ui.text("E", font(10.0, 800));
            let tall = self.ui.measure(size);
            let r = at(x, y + (tall.0 + tall.1 - 15.0) / 2.0, e.w + 8.0, 15.0);
            c.draw_rrect(round(r, 3.0), &fill(rgb(0xB3B8C4)));
            e.draw(c, x + 4.0, r.top + (15.0 - e.h) / 2.0, INK);
            x0 += r.width() + 6.0;
        }
        self.ui.cut(&t.artist, size, w - (x0 - x)).draw(c, x0, y, color);
    }
    /// A cover that fades in over the gradient once it has loaded.
    pub fn art(&mut self, c: &Canvas, i: u64, r: Rect, radius: f32, url: &str, zoom: f32) {
        self.art_px(c, i, r, radius, url, zoom, ((54.0 * self.ui.scale).ceil() as i32).min(120))
    }
    #[allow(clippy::too_many_arguments)]
    fn art_px(&mut self, c: &Canvas, i: u64, r: Rect, radius: f32, url: &str, zoom: f32, px: i32) {
        let image = self.images.get(url, px);
        let there = image.is_some() as u8 as f32;
        let seen = self.ui.fade_from(id("art", (i, url)), there, there, 0.35);
        if seen < 1.0 {
            let mut p = fill(WHITE);
            p.set_shader(across(r, place().into_iter()));
            c.draw_rrect(round(r, radius), &p);
        }
        if let Some(image) = image { picture(c, &image, r, radius, zoom, seen) }
    }
    /// Three bouncing bars over the artwork of the playing song.
    fn bars(&mut self, c: &Canvas, r: Rect, seen: f32, still: bool, kind: Kind) {
        c.draw_rrect(round(r, 16.0), &fill(black(0.5 * seen)));
        let moving = self.playing && !self.full && !self.ui.calm && !self.hidden;
        let alive = self.ui.fade(id("alive", 0), moving as u8 as f32, 0.25);
        let b = Beat { x: r.left + 17.0, y: r.bottom - 15.0, seen, alive: if self.ui.calm && self.playing { -1.0 } else { alive } };
        // Bars with nothing above them are drawn over the finished picture, so it does not have to be painted again for them
        let (top, end) = if kind == Kind::Queue { (self.ui.clip.top + 10.0, self.ui.clip.bottom - 18.0) } else { (93.0, self.bar_top) };
        if moving && still && seen >= 1.0 && r.top >= top && r.bottom <= end && !self.dialog_open && self.dialog.is_none() && self.closing.is_none() && self.flakes.is_empty() { return self.beats.push(b) }
        b.draw(c, self.ui.now);
        if moving { self.ui.later(0.05) }
    }
    fn note(&mut self, c: &Canvas, x: f32, y: f32, w: f32, browsing: bool) {
        if browsing && self.status == Status::Loading {
            for i in 0..9 {
                let t = if self.ui.calm { 1.0 } else { (self.ui.now + i as f64 * 0.12).rem_euclid(2.0) as f32 };
                let p = fill(white(0.12 * mix(0.4, 1.0, smooth(if t > 1.0 { 2.0 - t } else { t }))));
                let y = y + 70.0 * i as f32;
                c.draw_rrect(round(at(x + 8.0, y + 8.0, 54.0, 54.0), 16.0), &p);
                c.draw_rrect(round(at(x + 74.0, y + 29.0, (w - 16.0) * (0.3 + (i * 37 % 30) as f32 / 100.0), 12.0), 6.0), &p);
            }
            if !self.ui.calm { self.ui.later(0.033) }
            return
        }
        let offline = browsing && self.status == Status::Offline;
        let text = if offline { "Couldn't load songs. Check your connection." } else if browsing { "No songs found" }
            else if self.tab == Tab::Playlist { "Add songs with the three dots" } else if self.tab == Tab::Mix { "This mix has changed. There is a new one on the home page." } else if self.tab == Tab::Favorites { "Songs you give a heart show up here" } else { "Songs you play show up here" };
        let seen = self.ui.fade_from(id("note", (text, self.scene.as_str())), 0.0, 1.0, 0.3);
        let t = self.ui.cut(text, font(14.0, 400), w - 40.0);
        faded(c, at(x, y, w, 200.0), seen, || {
            t.draw(c, x + (w - t.w) / 2.0, y + 60.0 + 30.0 * (1.0 - seen), DIM);
            if offline { let wide = self.ui.pill_width("Try again"); self.ui.pill(c, at(x + (w - wide) / 2.0, y + 93.0, wide, 37.0), "Try again", true, Act::Retry) }
        });
    }
    fn searchbar(&mut self, c: &Canvas, m: Rect) {
        let r = at(m.left, 40.0, m.width() - 10.0, 53.0);
        self.ui.glass.blur(c, r, 99.0, if self.view.pos > 4.0 { glass::Look::Bent } else { glass::Look::Clear }, 1.0);
        self.ui.glass.dark(c, r, 99.0);
        self.ui.wall(r);
        let ring = self.ui.focus == SEARCH;
        let lit = self.ui.fade(id("ring", 0), ring as u8 as f32, 0.25);
        if lit > 0.0 {
            let mut p = fill(Color4f { a: lit, ..ICE });
            p.set_style(PaintStyle::Stroke).set_stroke_width(2.0);
            c.draw_rrect(round(r.with_outset((1.0, 1.0)), 99.0), &p);
        }
        self.ui.hit(r, SEARCH, Act::Search, "");
        let mut f = std::mem::take(&mut self.search);
        self.ui.field(c, &mut f, SEARCH, at(r.left + 22.0, r.top, r.width() - 44.0 - 46.0, 53.0), font(16.0, 400), "Search songs");
        let typed = !f.text.is_empty();
        self.search = f;
        let (seen, size) = (self.ui.fade(id("clear", 0), typed as u8 as f32, 0.25), self.ui.spring(id("clear", 1), if typed { 1.0 } else { 0.5 }, PRESS));
        let m = Point::new(r.right - 27.0, r.center_y());
        if seen > 0.0 { faded(c, at(m.x - 25.0, m.y - 25.0, 50.0, 50.0), seen, || scaled(c, size, m, ||
            self.ui.button(c, id("clear", 2), Icon::Close, m.x, m.y, 38.0, 20.0, (WHITE, WHITE), if typed { Act::Clear } else { Act::Search }, "Clear search"))) }
    }

    // ---- Playing song ----
    /// Large covers all load in the size of the full player, because a song and its playlist often share one.
    fn cover_px(&self) -> i32 { (400.0 * self.ui.scale).ceil() as i32 }
    pub fn covers(&mut self, c: &Canvas, r: Rect, radius: f32) {
        let now = self.ui.now;
        let t = |since: f64| { let t = ((now - since) as f32 / 0.35).clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(2) };
        let solid = self.cover.layers.iter().any(|l| l.2.is_none() && t(l.1) >= 1.0);
        if !solid {
            let mut p = fill(WHITE);
            p.set_shader(across(r, place().into_iter()));
            c.draw_rrect(round(r, radius), &p);
        }
        for (image, born, gone) in &self.cover.layers {
            let seen = t(*born) * gone.map_or(1.0, |g| 1.0 - t(g));
            if seen < 1.0 { self.ui.busy = true }
            let size = if self.ui.calm { 1.0 } else { mix(0.9, 1.0, t(*born)) };
            let n = c.save();
            c.clip_rrect(round(r, radius), None, true);
            picture(c, image, scaled_rect(r, size), if size < 1.0 { 0.0 } else { radius }, 1.0, seen);
            c.restore_to_count(n);
        }
        self.cover.layers.retain(|l| l.2.is_none_or(|g| now - g < 0.35));
    }
    fn aside(&mut self, c: &Canvas, r: Rect, h: f32) {
        self.ui.glass.pane(c, r, 28.0);
        self.ui.wall(r);
        let Some(t) = self.current() else { return };
        let (x, w) = (r.left + 14.0, r.width() - 28.0);
        let d = w.min(h * if h <= 610.0 { 0.18 } else if h <= 740.0 { 0.26 } else { 0.28 });
        let i = id("cover", 0);
        let goal = if !self.playing { 0.88 } else if self.ui.over(i) { 1.02 } else { 1.0 };
        let s = self.ui.spring(id("cover", 1), goal, ART);
        let cover = scaled_rect(at(x + (w - d) / 2.0, r.top + 18.0, d, d), s);
        glass::shadow(c, cover, 30.0 * s, 24.0 * s, 50.0 * s, 0.45);
        self.covers(c, cover, 30.0 * s);
        self.ui.outline(c, i, cover, 30.0 * s);
        self.ui.hit(cover, i, Act::OpenFull, "Open player");
        self.cover_box = cover;
        let mut y = r.top + 18.0 + d + 10.0;
        self.marquee(c, 1, &t.title, font(20.0, 700), at(x, y, w - 46.0, 27.0));
        self.artist(c, &t, x, y + 27.0, w - 46.0, SMALL, DIM);
        self.heart(c, id("heart", 1), &t, x + w - 19.0, y + 22.0, 1.0);
        y += 60.0;
        self.ui.text("Queue", font(17.0, 700)).draw(c, x, y, WHITE);
        y += 32.0;

        let area = at(x, y, w, r.bottom - 18.0 - y);
        if area.height() < 20.0 { return }
        let now = self.ui.now;
        let mut queued = std::mem::take(&mut self.queued);
        self.ui.busy |= queued.step(self.queue.total() + 14.0 - area.height(), now, self.ui.calm);
        // Keeps the playing song in sight when it changes
        if self.follow != (self.queue_run, self.lib.index) {
            self.follow = (self.queue_run, self.lib.index);
            queued.glide(self.lib.index as f32 * 70.0 - (area.height() * 0.2).min((area.height() - 70.0) / 2.0).max(0.0), 0.5, now);
            self.ui.busy = true;
        }
        let (y, wide) = (area.top - queued.pos, w - if queued.max > 0.0 { 8.0 } else { 0.0 });
        self.queued = queued;
        self.ui.clip = area;
        self.ui.areas.push((area, Area::Queue));
        masked(c, area.with_outset((4.0, 0.0)), &[(0.0, 0.0), (10.0, 1.0), (area.height() - 18.0, 1.0), (area.height(), 0.0)], || {
            self.tops.1 = y;
            let held = match self.drag { Drag::Lift(l) if l.live && l.queue => Some(l), _ => None };
            let rows = std::mem::replace(&mut self.queue, Rows::new(70.0));
            for (t, y0, since) in &rows.leaving { self.row(c, t, x, y + y0, wide, leaving(*since, now), false, Kind::Gone, 0) }
            for (i, row) in rows.all.iter().enumerate() {
                if (y + row.y - area.top).abs() > area.height() + 700.0 || held.is_some_and(|l| l.at == i) { continue }
                let p = row.pose(now, self.ui.calm);
                if y + p.y > area.bottom || y + p.y < area.top - 70.0 { continue }
                self.row(c, &row.item, x, y + p.y, wide, p, i == self.lib.index, Kind::Queue, i);
            }
            if let Some((l, row)) = held.and_then(|l| Some((l, rows.all.get(l.at)?))) { self.held_row(c, &row.item, x, wide, l.at == self.lib.index, Kind::Queue, l) }
            self.queue = rows;
            self.queue.gone(now);
        });
        self.thumb(c, Area::Queue, area);
        self.ui.clip = at(0.0, 0.0, 9999.0, 9999.0);
    }
    /// Long titles travel there and back once, and again under the mouse, instead of being cut off.
    pub fn marquee(&mut self, c: &Canvas, key: u64, words: &str, size: Type, r: Rect) {
        let now = self.ui.now;
        let text = self.ui.text(words, size);
        let over = self.ui.inside && !self.dialog_open && r.contains(self.ui.mouse);
        let e = self.titles.entry(key).or_insert_with(|| (words.into(), now, None));
        if e.0 != words { *e = (words.into(), now, None) }
        if over && e.2.is_none() { e.2 = Some(now) } else if !over && e.2.is_some() { e.2 = None; e.1 = now - 1000.0 }
        let t = Title { text, r, since: e.1, hovered: e.2 };
        if now - t.since < 0.3 { self.ui.busy = true }
        let quiet = self.dialog.is_none() && self.closing.is_none() && self.flakes.is_empty() && self.calls_for_overlay(key);
        if t.moves(now) && !self.ui.calm && quiet && !self.ui.busy { return self.moving.push(t) }
        t.draw(c, if self.ui.calm { t.since + 0.4 } else { now });
        if !self.ui.calm { if let Some(wait) = t.wait(now) { if wait > 0.0 { self.ui.later(wait) } else { self.ui.busy = true } } }
    }
    /// Whether the picture is at rest, so parts of it may move on top.
    fn calls_for_overlay(&self, key: u64) -> bool { if key == 2 { self.ui.now - self.full_at > 0.8 } else { !self.full && self.ui.now - self.full_at > 0.8 } }

    /// Which kind of screen this is, as far as the shaders it needs are concerned.
    pub fn kind(&self) -> u32 {
        [self.status == Status::Ready && !self.tracks.all.is_empty(), self.current().is_some(), self.playing, self.full, self.full && !self.words.is_empty(), self.dialog.is_some(), self.open.is_some(), self.tab == Tab::Home, !self.flakes.is_empty()]
            .iter().fold(0, |k, on| k * 2 + *on as u32)
    }
    /// Whether anything moves on top of the finished picture.
    pub fn overlaid(&self) -> bool { !self.beats.is_empty() || !self.moving.is_empty() || self.lit.is_some() }
    /// Draws what moves on top of the finished picture. Returns when it wants to be drawn again.
    pub fn overlay(&mut self, c: &Canvas) -> Option<Duration> {
        let (now, busy, wake) = (self.ui.now, self.ui.busy, self.ui.wake);
        let mut wait = None;
        if !self.beats.is_empty() { for b in &self.beats { b.draw(c, now) } wait = Some(48) }
        if !self.moving.is_empty() { for t in &self.moving { t.draw(c, now) } wait = Some(30) }
        if let Some(l) = self.lit.clone() { self.lit_overlay(c, &l); wait = Some(l.wait) }
        self.ui.busy = busy; self.ui.wake = wake;
        wait.map(Duration::from_millis)
    }
    /// Pictures that live on a graphics card that is gone.
    pub fn forget_pictures(&mut self) { self.logo = None; self.prints.clear() }

    // ---- Player bar ----
    fn footer(&mut self, c: &Canvas, r: Rect, narrow: bool) {
        self.ui.glass.dark(c, r, 32.0);
        self.ui.wall(r);
        let Some(t) = self.current() else { return };
        let gap = if narrow { 12.0 } else { 20.0 };
        let room = r.width() - 36.0 - gap * 2.0;
        let mid = (room * 1.7 / 3.7).max(300.0);
        let side = (room - mid) / 2.0;
        let b = at(r.left + 14.0, r.top + 13.0, side, 70.0);
        let i = id("mini", 0);
        let (over, s) = (self.ui.hover(i), self.ui.press(i, 0.97));
        scaled(c, s, b.center(), || {
            if over > 0.0 { c.draw_rrect(round(b, 24.0), &fill(white(0.08 * over))); }
            self.art(c, i, at(b.left + 8.0, b.top + 8.0, 54.0, 54.0), 16.0, &t.art, 1.0);
            self.ui.cut(&t.title, BOLD, side - 82.0).draw(c, b.left + 74.0, b.top + 17.0, WHITE);
            self.ui.cut(&t.artist, SMALL, side - 82.0).draw(c, b.left + 74.0, b.top + 36.0, DIM);
        });
        self.ui.outline(c, i, b, 24.0);
        self.ui.hit(b, i, Act::OpenFull, "Open player");

        let m = b.right + gap + mid / 2.0;
        self.buttons(c, m, r.top + 37.0, &[-108.0, -56.0, 0.0, 56.0, 108.0], 38.0, 22.0, 22.0, 46.0, 24.0);
        let long = mid.min(620.0);
        let (from, to) = self.times();
        let (a, z) = (self.ui.text(&from, TIME), self.ui.text(&to, TIME));
        a.draw(c, m - long / 2.0, r.top + 64.0, DIM);
        z.draw(c, m + long / 2.0 - z.w, r.top + 64.0, DIM);
        self.seekbar(c, at(m - long / 2.0 + a.w + 10.0, r.top + 62.0, long - a.w - z.w - 20.0, 20.0), 0);

        let wide = if narrow { 70.0 } else { 110.0 };
        let bar = at(r.right - 22.0 - wide, r.top + 38.0, wide, 20.0);
        self.ui.icon(c, Icon::Volume, bar.left - 20.0, r.top + 48.0, 20.0, DIM);
        let left = self.sleep_at.map(|t| ((t - self.ui.now) / 60.0).ceil().max(1.0));
        let (m, on) = (Point::new(bar.left - 62.0, r.top + 48.0), left.is_some());
        self.ui.button(c, id("sleep", 0), Icon::Moon, m.x, m.y, 38.0, 20.0, if on { (ICE, ICE) } else { (DIM, WHITE) }, Act::Sleep, "Sleep timer");
        if let Some(left) = left {
            self.ui.later(5.0);
            let t = self.ui.text(&format!("{left}m"), font(10.0, 700));
            t.draw(c, m.x - t.w / 2.0, m.y + 15.0, ICE);
        }
        self.ui.button(c, id("words", 0), Icon::Lines, bar.left - 102.0, m.y, 38.0, 22.0, (DIM, WHITE), Act::OpenFull, "Lyrics");
        // In a small window it is only in the settings
        if bar.left - 164.0 > b.right + gap + (mid + long) / 2.0 {
            let on = self.lib.equalizer.on;
            self.ui.button(c, id("tune", 0), Icon::Sliders, bar.left - 142.0, m.y, 38.0, 20.0, if on { (ICE, ICE) } else { (DIM, WHITE) }, Act::Equalizer, "Equalizer");
        }
        self.slider(c, bar, id("volume", 0), self.lib.volume as f32, Act::Volume(bar.left, bar.width()), matches!(self.drag, Drag::Volume(..)));
    }
    fn times(&mut self) -> (String, String) {
        let at = match self.seek_to() { Some(p) => p as f64 * self.duration, None => self.position() };
        if self.playing && !self.loading { self.ui.later((1.0 - at.fract()).clamp(0.02, 1.0)) }
        (clock(at), clock(self.duration))
    }
    pub fn seekbar(&mut self, c: &Canvas, r: Rect, n: u8) {
        let part = match self.seek_to() { Some(p) => p, None if self.duration > 0.0 => (self.position() / self.duration) as f32, None => 0.0 };
        // A step of half a pixel is the smallest one that can be seen
        if self.playing && self.duration > 0.0 { self.ui.later((self.duration / r.width() as f64 / 2.0).clamp(0.05, 1.0)) }
        self.slider(c, r, id("seek", n), part, Act::Seek(r.left, r.width()), self.seek_to().is_some());
    }
    fn slider(&mut self, c: &Canvas, r: Rect, i: u64, part: f32, act: Act, held: bool) {
        let tall = self.ui.spring(i, if held { 14.0 } else if self.ui.over(i) { 10.0 } else { 7.0 }, POP);
        let bar = at(r.left, r.center_y() - tall / 2.0, r.width(), tall);
        let n = c.save();
        c.clip_rrect(round(bar, 99.0), None, true);
        c.draw_rect(bar, &fill(white(0.25)));
        c.draw_rect(at(bar.left, bar.top, bar.width() * part.clamp(0.0, 1.0), tall), &fill(WHITE));
        c.restore_to_count(n);
        self.ui.outline(c, i, bar, 99.0);
        self.ui.hit(r, i, act, "");
    }
    /// Shuffle, previous, play, next and repeat around the middle x.
    #[allow(clippy::too_many_arguments)]
    pub fn buttons(&mut self, c: &Canvas, x: f32, y: f32, at_x: &[f32; 5], d: f32, small: f32, skip: f32, big: f32, sign: f32) {
        let i = id("buttons", big as u32);
        let lit = |on: bool| if on { (ICE, ICE) } else { (DIM, DIM) };
        self.ui.button(c, id("shuffle", i), Icon::Shuffle, x + at_x[0], y, d, small, lit(self.lib.shuffle), Act::Shuffle, "Shuffle");
        self.ui.button(c, id("prev", i), Icon::Prev, x + at_x[1], y, d, skip, (WHITE, WHITE), Act::Previous, "Previous song");
        self.ui.button(c, id("next", i), Icon::Next, x + at_x[3], y, d, skip, (WHITE, WHITE), Act::Next, "Next song");
        let tip = ["Repeat off", "Repeat all", "Repeat one"][self.lib.repeat.min(2) as usize];
        self.ui.button(c, id("repeat", i), Icon::Repeat, x + at_x[4], y, d, small, lit(self.lib.repeat > 0), Act::Repeat, tip);
        let one = self.ui.spring(id("one", i), if self.lib.repeat == 2 { 1.0 } else { 0.0 }, POP);
        if one > 0.02 {
            let t = self.ui.text("1", font(9.0, 800));
            scaled(c, one, Point::new(x + at_x[4], y), || t.draw(c, x + at_x[4] - t.w / 2.0, y - t.h / 2.0, ICE));
        }
        let p = id("play", i);
        let (over, s) = (self.ui.hover(p), self.ui.press(p, 0.92));
        let going = self.playing as u8 as f32;
        let (seen, size) = (self.ui.fade(id("going", i), going, 0.2), self.ui.spring(id("grown", i), going, POP));
        let busy = self.ui.fade(id("busy", i), self.loading as u8 as f32, 0.2);
        let m = Point::new(x + at_x[2], y);
        scaled(c, s, m, || {
            c.draw_circle(m, big / 2.0, &fill(blend(WHITE, rgb(0xDDF2FF), over)));
            for (icon, seen, size) in [(Icon::Play, 1.0 - seen, 1.0 - size), (Icon::Pause, seen, size)] {
                let a = seen * (1.0 - busy);
                if a > 0.01 { self.ui.icon(c, icon, m.x, m.y, sign * mix(0.3, 1.0, size), Color4f { a, ..INK }) }
            }
            if busy > 0.0 {
                let mut p = fill(Color4f { a: busy, ..INK });
                p.set_style(PaintStyle::Stroke).set_stroke_width(3.0).set_stroke_cap(PaintCap::Butt);
                let ring = Rect::from_xywh(m.x - big / 2.0 + 6.5, m.y - big / 2.0 + 6.5, big - 13.0, big - 13.0);
                c.draw_arc(ring, (self.ui.now / 0.8).fract() as f32 * 360.0 - 90.0, 180.0, false, &p);
                self.ui.busy = true;
            }
        });
        let r = at(m.x - big / 2.0, m.y - big / 2.0, big, big);
        self.ui.outline(c, p, r, 99.0);
        self.ui.hit(r, p, Act::Toggle, if self.playing { "Pause" } else { "Play" });
    }

    /// The scrollbar at the right end of an area.
    pub fn thumb(&mut self, c: &Canvas, a: Area, r: Rect) {
        let (pos, max) = { let s = self.scroll(a); (s.pos, s.max) };
        if max <= 0.5 { return }
        let tall = (r.height() * r.height() / (r.height() + max)).max(24.0);
        let room = r.height() - tall;
        let b = at(r.right - 8.0, r.top + room * pos / max, 8.0, tall);
        let i = id("thumb", a as u8);
        let held = matches!(self.drag, Drag::Thumb(x, ..) if x == a);
        let over = self.ui.fade(i, (held || self.ui.over(i)) as u8 as f32, 0.15);
        c.draw_rrect(round(b, 8.0), &fill(white(mix(0.18, 0.32, over))));
        self.ui.hit(b, i, Act::Thumb(a, max, room), "");
    }
}

pub fn scaled_rect(r: Rect, s: f32) -> Rect { let (w, h) = (r.width() * s, r.height() * s); at(r.center_x() - w / 2.0, r.center_y() - h / 2.0, w, h) }
/// Draws a square picture into a rounded square.
pub fn picture(c: &Canvas, image: &Image, r: Rect, radius: f32, zoom: f32, alpha: f32) {
    let mut p = Paint::default();
    p.set_anti_alias(true).set_alpha_f(alpha);
    if radius <= 0.0 { c.draw_image_rect_with_sampling_options(image, None::<(&Rect, SrcRectConstraint)>, r, sharp(), &p); return }
    let (d, w) = (scaled_rect(r, zoom), image.width() as f32);
    let mut m = skia_safe::Matrix::scale((d.width() / w, d.height() / image.height() as f32));
    m.post_translate((d.left, d.top));
    p.set_shader(image.to_shader((TileMode::Clamp, TileMode::Clamp), sharp(), &m));
    c.draw_rrect(round(r, radius), &p);
}
