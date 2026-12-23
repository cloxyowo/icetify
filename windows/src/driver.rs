//! Plays a script through the same doors as mouse and keyboard, for tests. Not part of releases.
use crate::{app::Key, Shell};
use skia_safe::{Contains, EncodedImageFormat, Point};
use std::time::{Duration, Instant};
use winit::event_loop::{ActiveEventLoop, ControlFlow};

pub struct Driver { lines: Vec<String>, at: usize, until: Instant, give_up: Option<Instant> }
impl Driver {
    pub fn new() -> Option<Driver> {
        let text = std::fs::read_to_string(std::env::var_os("ICETIFY_DRIVE")?).ok()?;
        Some(Driver { lines: text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect(), at: 0, until: Instant::now(), give_up: None })
    }
    pub fn state(shell: &mut Shell) -> serde_json::Value {
        let Some(a) = &mut shell.app else { return serde_json::Value::Null };
        let at = a.position();
        serde_json::json!({ "tab": a.tab.name(), "open": a.open.as_deref(), "status": format!("{:?}", a.status), "rows": a.tracks.all.iter().map(|r| r.item.title.clone()).collect::<Vec<_>>(),
            "queue": a.lib.queue.iter().map(|t| t.title.clone()).collect::<Vec<_>>(), "index": a.lib.index, "playing": a.playing, "loading": a.loading, "loaded": a.loaded, "at": at,
            "duration": a.duration, "favorites": a.lib.favorites.iter().map(|t| t.title.clone()).collect::<Vec<_>>(), "recent": a.lib.recent.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
            "playlists": a.lib.playlists.iter().map(|p| (p.name.clone(), p.tracks.len())).collect::<Vec<_>>(), "full": a.full, "words": a.words.len(), "wordsAre": format!("{:?}", a.words_are),
            "active": a.active, "lined": a.lined.pos, "dialog": a.dialog_open, "toast": a.toast.0, "shuffle": a.lib.shuffle, "repeat": a.lib.repeat, "volume": a.lib.volume, "style": a.lib.style, "tasks": a.ui.motions(), "drawn": a.ui.drawn,
            "search": a.search.text, "typed": a.typed.text, "festive": a.lib.festive, "scroll": a.view.pos, "sleep": a.sleep_at.is_some(), "offset": a.offset(), "focus": a.ui.focus, "ring": a.ui.ring,
            "busy": a.ui.busy, "equalizer": a.lib.equalizer, "sound": a.lib.equalizer.name(), "heard": *crate::eq::effect::METER.lock().unwrap(), "hits": a.ui.hits.len(), "layers": a.cover.layers.len(), "discord": a.discord_note(), "autoplay": a.lib.autoplay, "even": a.lib.even, "gain": a.gain(), "newer": a.newer.as_ref().map(|n| &n.0), "queued": a.queued.pos, "mixes": a.taste.home.mixes.iter().map(|m| (&m.name, m.tracks.len())).collect::<Vec<_>>(), "heard_songs": a.taste.heard.iter().map(|h| (&h.track.title, h.plays.round(), h.skips.round())).collect::<Vec<_>>(), "unknown": a.unknown(), "long": a.lib.queue.len(),
            "openRows": a.open.as_deref().and_then(|n| a.list(n)).map(|p| p.tracks.iter().map(|t| t.title.clone()).collect::<Vec<_>>()), "ahead": a.ahead.2.then_some(&a.ahead.0), "cover": a.cover.layers.last().map(|l| l.0.width()) })
    }
    pub fn step(&mut self, shell: &mut Shell, events: &ActiveEventLoop) {
        let hidden = shell.hidden();
        if hidden {
            let now = shell.now();
            if let Some(a) = &mut shell.app { a.tick(now); }
            if shell.dirty || Instant::now() >= shell.next { shell.draw() } else if Instant::now() >= shell.beat { shell.present() }
        }
        while Instant::now() >= self.until && self.at < self.lines.len() {
            let line = self.lines[self.at].clone();
            let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
            let n: Vec<f32> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
            let wait = |ms: u64| Instant::now() + Duration::from_millis(ms);
            match word {
                "wait" => self.until = wait(n[0] as u64),
                "move" => shell.moved(Point::new(n[0], n[1])),
                "down" => shell.button(true, events), "up" => shell.button(false, events),
                "click" => { shell.moved(Point::new(n[0], n[1])); shell.button(true, events); shell.draw(); shell.button(false, events) }
                // tap <part of the action or tooltip>; waits until it is there
                "tap" => {
                    let place = shell.app.as_ref().and_then(|a| a.ui.hits.iter().filter(|h| format!("{:?} {}", h.act, h.tip).contains(rest)).map(|h| (h.id, h.rect.center()))
                        .find(|(id, p)| a.ui.hits.iter().rev().find(|h| h.rect.contains(*p)).is_some_and(|h| h.id == *id)).map(|h| h.1));
                    let limit = *self.give_up.get_or_insert(wait(4000));
                    match place {
                        Some(p) => { self.give_up = None; shell.moved(p); shell.button(true, events); shell.draw(); shell.button(false, events) }
                        None if Instant::now() < limit => { self.until = wait(30); break }
                        None => { println!("{{\"missing\":{:?}}}", rest); self.give_up = None }
                    }
                }
                // until <json key> <value>, at most 15 seconds
                "until" => {
                    let (key, value) = rest.split_once(' ').unwrap_or((rest, "true"));
                    let limit = *self.give_up.get_or_insert(wait(15000));
                    let now = Self::state(shell)[key].to_string();
                    if now.trim_matches('"') != value && Instant::now() < limit { self.until = wait(20); break }
                    if now.trim_matches('"') != value { println!("{{\"never\":{:?},\"was\":{:?}}}", rest, now) }
                    self.give_up = None
                }
                "wheel" => { if let Some(a) = &mut shell.app { a.wheel(n[0]) } shell.redraw() }
                "type" => { if let Some(a) = &mut shell.app { a.typed(rest) } shell.redraw() }
                "key" => {
                    let last = rest.rsplit('+').next().unwrap_or("");
                    let key = match last { "Escape" => Key::Escape, "Tab" => Key::Tab, "Enter" => Key::Enter, "Space" => Key::Space, "Left" => Key::Left, "Right" => Key::Right, "Up" => Key::Up, "Down" => Key::Down,
                        "Home" => Key::Home, "End" => Key::End, "Backspace" => Key::Backspace, "Delete" => Key::Delete, x => Key::Letter(x.chars().next().unwrap_or(' ')) };
                    shell.key(key, rest.contains("Ctrl"), rest.contains("Shift"), events)
                }
                "size" => { if let Some(w) = &shell.window { let _ = w.request_inner_size(winit::dpi::LogicalSize::new(n[0], n[1])); } self.until = wait(100) }
                "focus" => { if let Some(a) = &mut shell.app { a.focused = n[0] > 0.0 } shell.redraw() }
                "shot" => { shell.draw(); if let Some(s) = &mut shell.screen {
                    let mut page = s.scene.clone();
                    let c = page.canvas();
                    if let Some(a) = &mut shell.app { let n = c.save(); c.reset_matrix(); c.scale((a.ui.scale, a.ui.scale)); a.overlay(c); c.restore_to_count(n); }
                    let image = s.scene.image_snapshot();
                    let data = image.encode(Some(&mut s.gpu), EncodedImageFormat::PNG, None);
                    match data { Some(d) => { let _ = std::fs::write(rest, d.as_bytes()); } None => println!("no picture") }
                } shell.redraw() }
                "state" => println!("{} {}", rest, Self::state(shell)),
                "frames" => { let t = Instant::now(); for _ in 0..n[0] as usize { shell.draw() } if let Some(s) = &mut shell.screen { s.gpu.submit(skia_safe::gpu::SyncCpu::Yes); } println!("{:.2} ms a frame", t.elapsed().as_secs_f64() * 1000.0 / n[0] as f64) }
                "trace" => if let Some(a) = &mut shell.app { a.ui.trace = n[0] > 0.0; println!("busy {} dirty {} wake {:.3} images", a.ui.busy, shell.dirty, a.ui.wake - a.ui.now) },
                "mem" => {
                    let ask = format!("$a=Get-Process -Id {};'{{0:N0}} MB private, {{1:N0}} MB working set' -f ($a.PrivateMemorySize64/1MB),($a.WorkingSet64/1MB)", std::process::id());
                    let gpu = shell.screen.as_ref().map(|s| s.gpu.resource_cache_usage());
                    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output();
                    println!("mem {rest}: {} skia {:?} images {}", out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default(), gpu.map(|g| (g.resource_count, g.resource_bytes >> 20)), shell.app.as_ref().map_or(0, |a| a.images.bytes()) >> 20)
                }
                "fps" => println!("fps {}", shell.app.as_mut().map_or(0, |a| std::mem::take(&mut a.ui.drawn)) as f64 / n[0] as f64),
                "quit" => { events.exit(); return }
                other => println!("unknown step {other}"),
            }
            self.at += 1;
        }
        if hidden { events.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(12))) }
        else { shell.next = shell.next.min(self.until.max(Instant::now() + Duration::from_millis(15))) }
    }
}
