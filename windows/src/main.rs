#![cfg_attr(not(feature = "driver"), windows_subsystem = "windows")]
//! The window: brings pictures from Skia to the screen and mouse and keys to the app.
#![cfg_attr(feature = "driver", recursion_limit = "256")]
mod anim; mod app; mod discord; mod eq; mod full; mod glass; mod images; mod net; mod pick; mod player; mod screen; mod store; mod taste; mod ui; mod view;
#[cfg(feature = "driver")] mod driver;

use app::{Act, App, Key, Msg};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use screen::Screen;
use skia_safe::{ColorType, Point};
use std::{sync::Arc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::LogicalSize, event::*, event_loop::*, keyboard::{Key as WKey, ModifiersState, NamedKey},
    platform::windows::{CornerPreference, WindowAttributesExtWindows}, window::{CursorIcon, Icon, ResizeDirection, Window, WindowId}};
use windows::{core::w, Win32::{Foundation::{GetLastError, ERROR_ALREADY_EXISTS}, System::Threading::CreateMutexW, UI::WindowsAndMessaging::*}};

struct Shell {
    window: Option<Window>, screen: Option<Screen>, app: Option<App>, proxy: EventLoopProxy<Msg>, start: Instant, next: Instant, beat: Instant, seen: Vec<u32>, warm: u32, keys: ModifiersState, clicks: (u32, Instant, Point),
    clip: Option<arboard::Clipboard>, cursor: CursorIcon, dirty: bool,
    #[cfg(feature = "driver")] driver: Option<driver::Driver>,
}

/// Windows' "Animation effects" switch.
fn calm() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), Default::default()); }
    !on.as_bool() || std::env::var_os("ICETIFY_CALM").is_some()
}

fn open_window(events: &ActiveEventLoop) -> Option<Window> {
    let icon = || -> Option<Icon> {
        let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(include_bytes!("../assets/icon.png")))?;
        let info = skia_safe::ImageInfo::new((64, 64), ColorType::RGBA8888, skia_safe::AlphaType::Unpremul, None);
        let mut pixels = vec![0u8; 64 * 64 * 4];
        let mut small = skia_safe::surfaces::raster_n32_premul((64, 64))?;
        small.canvas().draw_image_rect_with_sampling_options(&image, None, skia_safe::Rect::from_wh(64.0, 64.0),
            skia_safe::SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::Linear), &Default::default());
        small.read_pixels(&info, &mut pixels, 256, (0, 0));
        Icon::from_rgba(pixels, 64, 64).ok()
    };
    events.create_window(Window::default_attributes().with_title("Icetify").with_inner_size(LogicalSize::new(1280.0, 820.0)).with_min_inner_size(LogicalSize::new(940.0, 620.0))
        .with_decorations(false).with_visible(false).with_window_icon(icon()).with_undecorated_shadow(true).with_corner_preference(CornerPreference::Round)
        .with_class_name("IcetifyWindow").with_no_redirection_bitmap(true)).ok()
}
fn handle(w: &Window) -> isize { match w.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 } }

/// How many pixels a point has.
fn zoom(w: &Window) -> f32 {
    #[cfg(feature = "driver")] if let Some(k) = std::env::var("ICETIFY_ZOOM").ok().and_then(|z| z.parse().ok()) { return k }
    w.scale_factor() as f32
}

impl Shell {
    fn now(&self) -> f64 { self.start.elapsed().as_secs_f64() + 1000.0 }
    fn hidden(&self) -> bool { #[cfg(feature = "driver")] { std::env::var_os("ICETIFY_HIDDEN").is_some() } #[cfg(not(feature = "driver"))] { false } }
    fn redraw(&mut self) { self.dirty = true; if let Some(w) = &self.window { w.request_redraw() } }
    fn draw(&mut self) {
        let hidden = self.hidden();
        if !hidden { if let Some(s) = &self.screen { s.wait() } }
        let now = self.now();
        let (Some(w), Some(s), Some(app)) = (&self.window, &mut self.screen, &mut self.app) else { return };
        self.dirty = false;
        let size = w.inner_size();
        if app.hidden || size.width == 0 || size.height == 0 { return }
        let k = zoom(w);
        app.ui.now = now; app.ui.scale = k; app.maximized = w.is_maximized();
        let c = s.scene.canvas();
        c.reset_matrix();
        let n = c.save();
        c.scale((k, k));
        app.draw(c, size.width as f32 / k, size.height as f32 / k);
        c.restore_to_count(n);
        let moved = app.ui.find_hot();
        // AMD's driver keeps a processor core busy until every new shader was used some dozens of times. An app that rests
        // most of the time takes minutes to get there, so each kind of screen starts with a second and a half of full speed.
        if s.amd && !self.seen.contains(&app.kind()) { self.seen.push(app.kind()); self.warm = 90 }
        self.warm = self.warm.saturating_sub(1);
        self.dirty = app.ui.busy || moved || self.warm > 0;
        self.next = self.start + Duration::from_secs_f64((app.ui.wake.min(now + 3600.0) - 1000.0).max(0.0));
        self.present();
        if self.dirty { if let Some(w) = &self.window { w.request_redraw() } }
    }
    /// Puts the finished picture on the screen, with the parts that move all the time on top.
    fn present(&mut self) {
        let now = self.now();
        let (Some(w), Some(s), Some(app)) = (&self.window, &mut self.screen, &mut self.app) else { return };
        app.ui.now = now;
        let (k, mut wait) = (app.ui.scale, None);
        let shown = s.show(app.overlaid().then_some(|c: &skia_safe::Canvas| { c.scale((k, k)); wait = app.overlay(c) }));
        self.beat = Instant::now() + wait.unwrap_or(Duration::from_secs(1 << 30));
        if shown.is_err() {
            // The graphics driver was restarted or replaced: start over with a new device
            app.forget_pictures(); self.seen.clear();
            let size = w.inner_size();
            self.screen = None;
            self.screen = Screen::new(handle(w), (size.width, size.height)).ok();
            self.next = Instant::now() + Duration::from_millis(500);
        }
    }
    fn after_act(&mut self, events: &ActiveEventLoop) {
        let (Some(w), Some(app)) = (&self.window, &mut self.app) else { return };
        for a in std::mem::take(&mut app.window) { match a {
            Act::Minimize => w.set_minimized(true),
            Act::Maximize => w.set_maximized(!w.is_maximized()),
            Act::Export | Act::Restore => {
                let (proxy, owner, save) = (self.proxy.clone(), handle(w), matches!(a, Act::Export));
                std::thread::spawn(move || { let _ = proxy.send_event(Msg::Picked(save, pick::backup(owner, save))); });
            }
            _ => events.exit()
        } }
        let typing = app.typing_in().is_some();
        w.set_ime_allowed(typing);
        self.redraw();
    }
    /// The invisible frame that resizes the window.
    fn edge(&self) -> Option<ResizeDirection> {
        let (w, app) = (self.window.as_ref()?, self.app.as_ref()?);
        if w.is_maximized() { return None }
        let size = w.inner_size().to_logical::<f32>(w.scale_factor());
        let m = app.ui.mouse;
        let (l, r, t, b) = (m.x < 5.0, m.x > size.width - 5.0, m.y < 5.0, m.y > size.height - 5.0);
        Some(match (l, r, t, b) { (true, _, true, _) => ResizeDirection::NorthWest, (_, true, true, _) => ResizeDirection::NorthEast, (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast, (true, ..) => ResizeDirection::West, (_, true, ..) => ResizeDirection::East, (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South, _ => return None })
    }
    fn point(&mut self) {
        let edge = self.edge();
        let Some(app) = &mut self.app else { return };
        let act = app.ui.hot.first().and_then(|i| app.ui.hits.iter().find(|h| h.id == *i)).map(|h| &h.act);
        let cursor = match (edge, act) {
            (Some(e), _) if app.ui.down == 0 => e.into(),
            _ if matches!(app.drag, app::Drag::Lift(l) if l.live) => CursorIcon::Grabbing,
            (_, Some(Act::Search | Act::Type)) => CursorIcon::Text,
            (_, Some(Act::Swipe)) => if app.ui.down != 0 { CursorIcon::Grabbing } else { CursorIcon::Grab },
            (_, None | Some(Act::None | Act::Logo | Act::CloseDialog | Act::Thumb(..) | Act::Minimize | Act::Maximize | Act::Quit)) => CursorIcon::Default,
            _ => CursorIcon::Pointer };
        if cursor != self.cursor { self.cursor = cursor; if let Some(w) = &self.window { w.set_cursor(cursor) } }
    }
    pub fn moved(&mut self, to: Point) {
        let Some(app) = &mut self.app else { return };
        let marquee = app.titles.len() > 0;
        app.ui.mouse = to; app.ui.inside = true;
        app.drags();
        let tip = app.ui.tip_since;
        if app.ui.find_hot() || app.drag != app::Drag::None || marquee && tip < f64::MAX { self.redraw() }
        self.point();
    }
    pub fn button(&mut self, down: bool, events: &ActiveEventLoop) {
        let edge = self.edge();
        let Some(app) = &mut self.app else { return };
        if down {
            if let (Some(e), Some(w)) = (edge, &self.window) { let _ = w.drag_resize_window(e); return }
            let m = app.ui.mouse;
            let again = self.clicks.1.elapsed() < Duration::from_millis(500) && (m.x - self.clicks.2.x).abs() + (m.y - self.clicks.2.y).abs() < 6.0;
            self.clicks = (if again { self.clicks.0 + 1 } else { 1 }, Instant::now(), m);
            if !app.press(self.clicks.0) && m.y < 38.0 {
                if let Some(w) = &self.window { if self.clicks.0 == 2 { w.set_maximized(!w.is_maximized()) } else { let _ = w.drag_window(); } }
            }
        } else { app.release() }
        self.after_act(events);
        self.point();
    }
    pub fn key(&mut self, key: Key, ctrl: bool, shift: bool, events: &ActiveEventLoop) {
        let now = self.now();
        let Some(app) = &mut self.app else { return };
        app.ui.now = now;
        let clip = &mut self.clip;
        app.key(key, ctrl, shift, &mut |text| {
            if clip.is_none() { *clip = arboard::Clipboard::new().ok() }
            match text { Some(t) => { clip.as_mut()?.set_text(t).ok()?; None } None => clip.as_mut()?.get_text().ok() }
        });
        self.after_act(events);
    }
}

impl ApplicationHandler<Msg> for Shell {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() { return }
        let Some(window) = open_window(events) else { return events.exit() };
        let size = window.inner_size();
        match Screen::new(handle(&window), (size.width, size.height)) {
            Ok(s) => self.screen = Some(s),
            Err(e) => {
                let text = windows::core::HSTRING::from(format!("Icetify could not start its graphics ({e}). Updating the graphics driver usually helps."));
                unsafe { MessageBoxW(None, &text, w!("Icetify"), MB_OK | MB_ICONERROR) };
                return events.exit()
            }
        }
        self.window = Some(window);
        let (proxy, now) = (self.proxy.clone(), self.now());
        let mut app = App::new(Arc::new(move |m| { let _ = proxy.send_event(m); }), now);
        app.ui.calm = calm();
        self.app = Some(app);
        self.draw();
        if let (Some(w), false) = (&self.window, self.hidden()) { w.set_visible(true); w.request_redraw() }
        #[cfg(not(feature = "driver"))] std::thread::spawn(net::update_tools);
    }
    fn user_event(&mut self, events: &ActiveEventLoop, m: Msg) {
        let now = self.now();
        let Some(app) = &mut self.app else { return };
        app.ui.now = now;
        app.answer(m);
        self.after_act(events);
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let now = self.now();
        let Some(app) = &mut self.app else { return };
        app.ui.now = now;
        match e {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                app.hidden = size.width == 0 || size.height == 0;
                if app.hidden { return }
                if let Some(s) = &mut self.screen { if s.resize((size.width, size.height)).is_err() { app.forget_pictures(); self.screen = None } }
                if let (None, Some(w)) = (&self.screen, &self.window) { self.screen = Screen::new(handle(w), (size.width, size.height)).ok() }
                self.draw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::Focused(on) => { app.focused = on; app.ui.calm = calm(); if !on { app.ui.inside = false; app.ui.down = 0 } self.redraw() }
            WindowEvent::Occluded(on) => { app.hidden = on; self.redraw() }
            WindowEvent::ModifiersChanged(m) => self.keys = m.state(),
            WindowEvent::CursorMoved { position, .. } => { let k = self.window.as_ref().map_or(1.0, |w| w.scale_factor()); self.moved(Point::new((position.x / k) as f32, (position.y / k) as f32)) }
            WindowEvent::CursorLeft { .. } => { if app.ui.down == 0 { app.ui.inside = false; self.redraw() } }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => self.button(state == ElementState::Pressed, events),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => { app.act(Act::CloseFull); self.after_act(events) }
            WindowEvent::MouseWheel { delta, .. } => {
                let by = match delta { MouseScrollDelta::LineDelta(_, y) => y * 100.0, MouseScrollDelta::PixelDelta(p) => p.y as f32 };
                app.wheel(-by);
                self.redraw();
            }
            WindowEvent::Ime(ime) => {
                match ime {
                    Ime::Commit(t) => app.typed(&t),
                    Ime::Preedit(t, _) => if let Some(f) = app.typing_in() { f.ime = t },
                    _ => {}
                }
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => {
                let (ctrl, shift, alt) = (self.keys.control_key(), self.keys.shift_key(), self.keys.alt_key());
                let key = match &event.logical_key {
                    WKey::Named(n) => match n {
                        NamedKey::Escape => Key::Escape, NamedKey::Tab => Key::Tab, NamedKey::Enter => Key::Enter, NamedKey::Space => Key::Space, NamedKey::ArrowLeft => Key::Left,
                        NamedKey::ArrowRight => Key::Right, NamedKey::ArrowUp => Key::Up, NamedKey::ArrowDown => Key::Down, NamedKey::Home => Key::Home, NamedKey::End => Key::End,
                        NamedKey::PageUp => Key::PageUp, NamedKey::PageDown => Key::PageDown, NamedKey::Backspace => Key::Backspace, NamedKey::Delete => Key::Delete, _ => return },
                    WKey::Character(s) => Key::Letter(s.chars().next().unwrap_or(' ').to_ascii_lowercase()),
                    _ => return };
                // Alt and Ctrl together make letters like @ on many keyboards
                if app.typing_in().is_some() && (ctrl == alt) { if let Some(t) = event.text.as_deref().filter(|t| t.chars().all(|c| !c.is_control())) { app.typed(t); return self.redraw() } }
                self.key(key, ctrl, shift, events);
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        #[cfg(feature = "driver")]
        if let Some(mut d) = self.driver.take() { d.step(self, events); self.driver = Some(d); if self.hidden() { return } }
        let now = self.now();
        let Some(app) = &mut self.app else { return };
        let due = app.tick(now);
        let late = Instant::now() >= self.next;
        if late { self.redraw(); self.next = Instant::now() + Duration::from_secs(3600) }
        else if !self.dirty && Instant::now() >= self.beat { self.present() }
        let due = self.start + Duration::from_secs_f64((due.min(now + 3600.0) - 1000.0).max(0.0));
        events.set_control_flow(ControlFlow::WaitUntil(self.next.min(due).min(self.beat)));
    }
    fn exiting(&mut self, _: &ActiveEventLoop) { if let Some(app) = &mut self.app { app.quit(); app.forget_pictures() } self.screen = None }
}

fn main() {
    // A second start shows the window that is already open
    let test = std::env::var_os("ICETIFY_DATA").is_some();
    if !test { unsafe {
        let lock = CreateMutexW(None, false, w!("IcetifyIsRunning"));
        if lock.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(w!("IcetifyWindow"), None) {
                if IsIconic(other).as_bool() { let _ = ShowWindow(other, SW_RESTORE); }
                let _ = SetForegroundWindow(other);
            }
            return
        }
    } }
    let events = EventLoop::<Msg>::with_user_event().build().expect("no event loop");
    let now = Instant::now();
    let mut shell = Shell { window: None, screen: None, app: None, proxy: events.create_proxy(), start: now, next: now, beat: now, seen: vec![], warm: 0, keys: Default::default(), clicks: (0, now, Point::default()), clip: None,
        cursor: CursorIcon::Default, dirty: true, #[cfg(feature = "driver")] driver: driver::Driver::new() };
    let _ = events.run_app(&mut shell);
}
