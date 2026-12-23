//! What the app knows and what every click, key and answer from the internet does to it.
use crate::{anim::*, discord::{self, Song, Want}, eq, glass::Aurora, images::{Images, Shared}, net::{self, Line}, player::{Event, Player}, store::{self, Library, Playlist, Track, Tracks}, taste::{self, Home, Likes, Mix, Taste}, ui::*};
use skia_safe::{Contains, Image, Point, Rect};
use windows::Media::Core::MediaSource;
use std::{collections::HashMap, hash::{BuildHasher, Hasher}, sync::{mpsc::Sender, Arc}, time::{SystemTime, UNIX_EPOCH}};

pub type Res<T> = Result<T, String>;
pub enum Msg { Found(u64, Res<Tracks>), Stream(u64, Res<MediaSource>), Lyrics(String, Res<Vec<Line>>), Imported(Res<Playlist>), Image(String, bool, Option<Shared>), Player(Event), Discord(&'static str),
    Radio(u64, Res<Tracks>), Newer(Option<(String, String)>), Picked(bool, Option<std::path::PathBuf>), Home(Option<Home>) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { Home, Browse, Favorites, Recent, Playlist, Mix }
impl Tab { pub fn name(self) -> &'static str { ["Home", "Browse", "Favorites", "Recent", "Playlist", "Mix"][self as usize] } }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status { Ready, Loading, Offline }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area { View, Places, Queue, Lines, Dialog }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WordsAre { Loading, Failed, Missing, Ready }
pub enum Dialog { Menu(Arc<Track>), Delete, Rename(&'static str), Import { busy: bool, note: &'static str }, Settings, Equalizer }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag { None, Seek(f32, f32), Volume(f32, f32), Swipe(f32), Thumb(Area, f32, f32, f32), Select(f32), Band(usize, f32, f32), Lift(Lift) }
/// A song that is held with the mouse: where it is in its list, how far below its top edge it is held, and whether it has moved yet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lift { pub queue: bool, pub at: usize, pub grab: f32, pub from: f32, pub live: bool }
/// The songs that follow the last one: which song they were asked for, and whether they play as soon as they are there.
#[derive(Default)]
struct More { run: u64, seed: String, busy: bool, failed: bool, go: bool }

#[derive(Clone, Debug)]
pub enum Act {
    None, Logo, Go(Tab), OpenList(Arc<str>), ImportDialog, Genre(usize), Clear, Search, Row(usize), Heart(Arc<Track>), Menu(Arc<Track>), Unlist(String),
    PlayAll, ShuffleAll, DeleteDialog, Retry, OpenFull, CloseFull, Sleep, QueueRow(usize), Dequeue(usize), Shuffle, Previous, Toggle, Next, Repeat,
    Seek(f32, f32), Volume(f32, f32), Style(&'static str), Shift(f64), Line(f64), RetryLyrics, Swipe, Thumb(Area, f32, f32), CloseDialog, PlayNext, AddToQueue,
    MoreFrom, AddTo(String), Type, Create, DeleteList, Import, Settings, DiscordOn, Equalizer, EqualizerOn, Preset(usize), Custom, Band(usize, f32, f32), Minimize, Maximize, Quit,
    Radio, Autoplay, Even, RenameDialog, Rename, Export, Restore, Update, OpenMix(usize), PlayMix(usize), KeepMix, Shelf(f32), NotForMe,
}

pub const GENRES: [&str; 5] = ["Trending", "Electronic", "Hip-Hop/Rap", "Pop", "Lo-Fi"];
pub const STYLES: [&str; 5] = ["Glow", "Bounce", "Wave", "Rise", "Typewriter"];
pub const PUBLIC: &str = "Type a name for an empty playlist, or paste a link to import one. It has to be public; Spotify gives about the first 100 songs.";
pub const SEARCH: u64 = 1;
pub const TYPED: u64 = 2;

/// The cover of the playing song; a new one fades in over the old one.
#[derive(Default)]
pub struct Cover { pub url: Option<String>, pub layers: Vec<(Image, f64, Option<f64>)>, waiting: bool }
pub struct Flake { pub x: f32, pub size: f32, pub alpha: f32, pub long: f32, pub start: f32 }
pub struct LineBox { pub y: f32, pub h: f32, pub words: Vec<(String, f32, f32, f32)> }

pub struct App {
    pub ui: Ui, pub lib: Library, pub images: Images, pub aurora: Aurora, player: Option<Player>, send: Arc<dyn Fn(Msg) + Send + Sync>,
    pub tab: Tab, pub genre: usize, pub open: Option<Arc<str>>, online: Tracks, pub status: Status, search_run: u64, pub search: Field, typing: Option<f64>,
    pub loaded: Option<String>, load_run: u64, resume_at: f64, failures: u32, retried: bool, pub sleep_at: Option<f64>, pub loading: bool, pub playing: bool,
    pub duration: f64, clock: (f64, f64), pub queue_run: u64, pub follow: (u64, usize),
    pub full: bool, pub full_at: f64, pub closing: Option<f64>, pub swiped: (f32, f64),
    pub words: Vec<Line>, words_for: Option<String>, pub words_are: WordsAre, ask_words: Option<f64>, pub active: isize, pub browse_until: f64, pub words_at: f64,
    pub boxes: (u64, Vec<LineBox>, f32), pub prints: HashMap<(usize, u8), (Image, f64)>,
    pub tracks: Rows<Arc<Track>>, pub queue: Rows<Arc<Track>>, pub lists: Rows<Arc<str>>, pub scene: String, pub head_at: f64, dirty: bool,
    pub view: Scroll, pub places: Scroll, pub lined: Scroll, pub queued: Scroll, pub sheet: Scroll,
    pub dialog: Option<Dialog>, pub dialog_open: bool, pub typed: Field, pub toast: (String, f64), pub drag: Drag,
    save_at: Option<f64>, position_at: f64, taps: (u32, f64), pub flakes: Vec<Flake>, pub snow: (f32, f64), pub focused: bool, pub hidden: bool, pub maximized: bool,
    pub window: Vec<Act>, pub cover: Cover, pub cover_box: Rect, pub logo: Option<(u32, Image)>, pub titles: HashMap<u64, (String, f64, Option<f64>)>, pub boot: f64, pub beat: (String, f64), pub dropped: [(f32, bool); 2], pub art_width: f32, pub browsed: bool, pub beats: Vec<crate::view::Beat>, pub moving: Vec<crate::view::Title>, pub lit: Option<crate::full::Lit>, pub bar_top: f32,
    discord: Option<Sender<Option<Want>>>, told: Option<Want>, says: &'static str,
    /// What shuffle plays after a song, and the song whose link is fetched early, when, and whether that was done.
    pick: (String, String), pub ahead: (String, f64, bool),
    /// What was learned about the listener, a newer home page that waits until nobody looks at the old one, and when to try again.
    pub taste: Taste, waiting_home: Option<Home>, home_busy: bool, home_at: f64, hearing: Option<Arc<Track>>, pub shelf: Scroll,
    more: More, pub newer: Option<(String, String)>,
    /// Where the first row of the song list and of the queue is on the screen, and when a held song was last moved.
    pub tops: (f32, f32), lifted_at: f64,
}

/// Whether something typed is meant as the address of a playlist, not its name.
pub fn is_link(s: &str) -> bool { ["://", "spotify:", "spotify.com", "youtube.com", "youtu.be"].iter().any(|p| s.contains(p)) }
pub fn random(n: usize) -> usize { std::collections::hash_map::RandomState::new().build_hasher().finish() as usize % n.max(1) }
fn is(t: &Arc<Track>, id: &str) -> bool { t.id == id }

impl App {
    pub fn new(send: Arc<dyn Fn(Msg) + Send + Sync>, now: f64) -> App {
        let lib = store::load();
        let (tell, resume_at) = (send.clone(), lib.at);
        let mut app = App { ui: Ui::new(), images: Images::new(move |m| tell(m)), aurora: Aurora::default(), player: None, send, tab: Tab::Home, genre: 0,
            open: None, online: vec![], status: Status::Loading, search_run: 0, search: Field::default(), typing: None, loaded: None, load_run: 0, resume_at,
            failures: 0, retried: false, sleep_at: None, loading: false, playing: false, duration: 0.0, clock: (0.0, 0.0), queue_run: 0, follow: (9, 0), full: false,
            full_at: 0.0, closing: None, swiped: (0.0, -9.0), words: vec![], words_for: None, words_are: WordsAre::Loading, ask_words: None, active: -2,
            browse_until: 0.0, words_at: 0.0, boxes: (0, vec![], 0.0), prints: HashMap::new(), tracks: Rows::new(70.0), queue: Rows::new(70.0),
            lists: Rows::new(52.0), scene: String::new(), head_at: 0.0, dirty: true, view: Scroll::default(), places: Scroll::default(), lined: Scroll::default(),
            queued: Scroll::default(), sheet: Scroll::default(), dialog: None, dialog_open: false, typed: Field::default(), toast: (String::new(), 0.0),
            drag: Drag::None, save_at: None, position_at: 0.0, taps: (0, 0.0), flakes: vec![], snow: (0.0, 0.0), focused: true, hidden: false, maximized: false, window: vec![],
            cover: Cover::default(), cover_box: Rect::default(), logo: None, titles: HashMap::new(), boot: now, beat: (String::new(), -9.0), dropped: Default::default(), art_width: 400.0, browsed: false, beats: vec![], moving: vec![], lit: None, bar_top: 0.0, discord: None, told: None, says: "", pick: Default::default(), ahead: Default::default(),
            taste: Taste::load(), waiting_home: None, home_busy: false, home_at: 0.0, hearing: None, shelf: Scroll::default(),
            more: More::default(), newer: None, tops: (0.0, 0.0), lifted_at: 0.0, lib };
        app.ui.now = now;
        app.tune();
        app.snowfall();
        if app.browsing() { app.find() } else { app.status = Status::Ready }
        app.make_home();
        app.work(|| Msg::Newer(net::newer()));
        app
    }
    fn now(&self) -> f64 { self.ui.now }
    fn work(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let send = self.send.clone();
        std::thread::spawn(move || send(job()));
    }
    pub fn touch(&mut self) { self.dirty = true }
    /// Many changes in a row are written to disk once.
    fn persist(&mut self) { self.save_at = Some(self.now() + 0.4); self.dirty = true }
    pub fn save(&mut self) { self.save_at = None; self.lib.at = self.position(); store::save(&self.lib) }
    pub fn quit(&mut self) { self.moved_on(false); if self.save_at.is_some() { self.save() } else { let at = self.position(); store::save_position(at) } }
    pub fn say(&mut self, text: impl Into<String>) { self.toast = (text.into(), self.now() + 3.0) }

    pub fn current(&self) -> Option<Arc<Track>> { self.lib.queue.get(self.lib.index).cloned() }
    pub fn liked(&self, id: &str) -> bool { self.lib.favorites.iter().any(|t| is(t, id)) }
    pub fn list(&self, name: &str) -> Option<&Playlist> { self.lib.playlists.iter().find(|p| p.name == name) }
    pub fn searching(&self) -> bool { !self.search.text.trim().is_empty() }
    pub fn browsing(&self) -> bool { self.searching() || self.tab == Tab::Browse || self.tab == Tab::Home && self.unknown() }
    /// Whether there is nothing to build a home page from yet. It shows the charts then.
    pub fn unknown(&self) -> bool { self.taste.home.songs.is_empty() }
    pub fn mix(&self) -> Option<&Mix> { self.taste.home.mixes.iter().find(|m| Some(m.name.as_str()) == self.open.as_deref()) }
    pub fn offset(&self) -> f64 { self.current().and_then(|t| self.lib.offsets.get(&t.id).copied()).unwrap_or(0.0) }
    fn shown(&self) -> Tracks {
        if self.browsing() { return self.online.clone() }
        match self.tab {
            Tab::Favorites => self.lib.favorites.clone(),
            Tab::Recent => self.lib.recent.clone(),
            Tab::Home => self.taste.home.songs.clone(),
            Tab::Mix => self.mix().map(|m| m.tracks.clone()).unwrap_or_default(),
            _ => self.open.as_deref().and_then(|n| self.list(n)).map(|p| p.tracks.clone()).unwrap_or_default(),
        }
    }
    /// Seconds into the song. Windows is asked twice a second; in between the clock runs on its own.
    pub fn position(&mut self) -> f64 {
        if self.loaded.is_none() { return self.resume_at }
        let now = self.now();
        let guess = self.clock.0 + if self.playing && !self.loading { now - self.clock.1 } else { 0.0 };
        if now - self.clock.1 > 0.5 || !self.playing && now - self.clock.1 > 0.1 {
            if let Some(p) = &self.player {
                let real = p.position();
                self.clock = (if (real - guess).abs() > 0.06 { real } else { guess }, now);
                let long = p.duration();
                if long > 0.0 { self.duration = long }
                return self.clock.0
            }
        }
        if self.duration > 0.0 { guess.min(self.duration) } else { guess }
    }

    /// Brings the lists on screen in step with the library.
    pub fn sync(&mut self) {
        if !std::mem::take(&mut self.dirty) { return }
        let (now, query) = (self.now(), self.search.text.trim().to_string());
        let scene = if !query.is_empty() { format!("search {query}") } else if self.tab == Tab::Browse { format!("Browse {}", GENRES[self.genre]) }
            else if self.tab == Tab::Home { format!("Home {}", self.taste.home.made) }
            else { format!("{} {}", self.tab.name(), self.open.as_deref().unwrap_or("")) };
        if self.scene != scene { self.scene = scene.clone(); self.view.jump(0.0); self.head_at = now }
        let list = if self.browsing() && self.status != Status::Ready { vec![] } else { self.shown() };
        let by_id = |t: Arc<Track>| (Arc::from(t.id.as_str()), t);
        self.tracks.sync(list.into_iter().map(by_id), &scene, now);
        self.queue.sync(self.lib.queue.iter().cloned().map(by_id), &self.queue_run.to_string(), now);
        self.lists.sync(self.lib.playlists.iter().map(|p| { let n: Arc<str> = p.name.as_str().into(); (n.clone(), n) }), "lists", now);
    }
    /// Loads the cover of the playing song and hands its colours to the background.
    pub fn sync_cover(&mut self, px: i32) {
        let url = self.current().map(|t| t.art.clone()).unwrap_or_default();
        if self.cover.url.as_deref() != Some(url.as_str()) { self.cover.url = Some(url.clone()); self.cover.waiting = true }
        let (over, image, wash) = self.images.large(&url, px);
        if !self.cover.waiting || !over { return }
        self.cover.waiting = false;
        let now = self.now();
        for l in &mut self.cover.layers { l.2.get_or_insert(now); }
        if let Some(i) = image { self.cover.layers.push((i, now, None)) }
        self.aurora.cover(&url, wash);
    }

    // ---- Browsing ----
    fn go(&mut self, tab: Tab, list: Option<Arc<str>>) {
        self.tab = tab; self.open = list; self.search.set(""); self.status = Status::Ready; self.typing = None; self.search_run += 1;
        if let Some(h) = self.waiting_home.take_if(|_| tab != Tab::Mix) { self.taste.home = h; self.taste.save() }
        if self.browsing() { self.find() } else { self.touch() }
        if tab == Tab::Home { self.make_home() }
    }
    fn find(&mut self) {
        self.search_run += 1;
        let (run, query) = (self.search_run, self.search.text.trim().to_string());
        self.online.clear(); self.status = Status::Loading; self.images.retry(); self.touch();
        let genre = if self.tab == Tab::Home { 0 } else { self.genre };
        self.work(move || Msg::Found(run, if query.is_empty() { net::chart(genre).or_else(|_| net::search(&format!("{} hits", GENRES[genre]))) } else { net::search(&query) }));
    }

    // ---- Taste ----
    /// Puts a new home page together when the old one had its time.
    fn make_home(&mut self) {
        #[cfg(feature = "driver")] if std::env::var_os("ICETIFY_RADIO").is_none() && std::env::var_os("ICETIFY_HOME").is_none() { return }
        let now = taste::clock();
        if self.home_busy || self.now() < self.home_at || !self.taste.stale(now) { return }
        self.home_busy = true;
        let likes = Likes::new(&self.lib, &self.taste, now);
        self.work(move || Msg::Home(taste::build(&likes, now, |t| net::radio(t).ok())));
    }
    fn home_arrived(&mut self, home: Option<Home>) {
        self.home_busy = false;
        let Some(h) = home else { self.home_at = self.now() + 60.0; return };
        if h.songs.is_empty() { return }
        // Nobody wants the songs to change while they choose one
        if self.tab == Tab::Mix || self.tab == Tab::Home && !self.unknown() && self.now() - self.boot > 6.0 { self.waiting_home = Some(h); return }
        self.taste.home = h; self.taste.save();
        if self.tab == Tab::Home && !self.searching() { self.status = Status::Ready; self.search_run += 1 }
        self.touch();
    }
    /// Remembers how much of the song was heard. Leaving early only counts as skipping when something else plays instead.
    fn moved_on(&mut self, skipped: bool) {
        let Some(t) = self.hearing.take() else { return };
        let (at, long) = (self.position(), self.duration);
        if !skipped && at < 120.0 && at < long / 2.0 { return }
        if self.taste.listened(&t, at, long, taste::clock()) { self.taste.save() }
        if self.unknown() { self.make_home() }
    }
    fn typed_search(&mut self) { self.search_run += 1; self.typing = Some(self.now() + 0.4) }

    // ---- Playing ----
    fn play(&mut self, list: Tracks, i: usize, shuffle: Option<bool>) {
        if list.is_empty() { return }
        if let Some(s) = shuffle { self.lib.shuffle = s }
        self.lib.queue = list; self.lib.index = i; self.queue_run += 1; self.failures = 0;
        self.more = More { run: self.more.run + 1, ..Default::default() };
        self.start(0.0, false);
    }
    /// Plays a song that belongs to no list, and then what someone who picked it might like.
    fn single(&mut self, t: Arc<Track>) { self.play(vec![t], 0, None); self.ask_more() }
    /// Plays a song and then others like it. A song that is playing already just goes on.
    fn radio(&mut self, t: Arc<Track>) {
        if self.loaded.as_ref() == Some(&t.id) && self.current().is_some_and(|c| c.id == t.id) {
            self.lib.queue = vec![t]; self.lib.index = 0; self.lib.shuffle = false; self.queue_run += 1; self.persist();
        } else { self.play(vec![t], 0, Some(false)) }
        self.ask_more();
    }
    /// Whether the music ends after this song unless similar ones are found.
    fn runs_out(&self) -> bool {
        let n = self.lib.queue.len();
        self.lib.autoplay && self.lib.repeat == 0 && n > 0 && self.lib.index + 1 >= n && !(self.lib.shuffle && n > 1)
    }
    fn ask_more(&mut self) {
        let Some(t) = self.current() else { return };
        self.more = More { run: self.more.run + 1, seed: t.id.clone(), busy: true, failed: false, go: false };
        let (run, likes, home) = (self.more.run, Likes::new(&self.lib, &self.taste, taste::clock()), self.taste.home.songs.clone());
        self.work(move || Msg::Radio(run, net::radio(&t).map(|found| likes.follow(&t, found, &home))));
    }
    fn more_arrived(&mut self, found: Res<Tracks>) {
        let go = std::mem::take(&mut self.more.go);
        self.more.busy = false;
        let same = |a: &Track, b: &Track| a.id == b.id || a.title.eq_ignore_ascii_case(&b.title) && a.artist.eq_ignore_ascii_case(&b.artist);
        let new: Tracks = found.unwrap_or_default().into_iter().filter(|t| !self.lib.queue.iter().any(|q| same(q, t))).collect();
        self.more.failed = new.is_empty();
        if self.more.failed {
            if go { self.loading = false; self.say("Couldn't find more songs") }
            return
        }
        self.lib.queue.extend(new);
        self.persist();
        if go { self.lib.index += 1; self.start(0.0, false) }
    }
    fn silence(&mut self) {
        self.load_run += 1;
        if let Some(p) = &self.player { p.stop() }
        self.playing = false; self.loaded = None; self.duration = 0.0;
    }
    fn start(&mut self, at: f64, fresh: bool) {
        let Some(t) = self.current() else { return };
        if !fresh { self.moved_on(true) }
        self.silence();
        self.resume_at = at; self.loading = true;
        if !fresh { self.retried = false }
        self.more.go = false;
        self.lib.recent.retain(|x| x.id != t.id);
        self.lib.recent.insert(0, t.clone());
        self.lib.recent.truncate(30);
        self.persist(); self.load_words();
        let run = self.load_run;
        self.work(move || Msg::Stream(run, net::stream(&t, fresh).and_then(|url| crate::player::source(&url).map_err(|e| e.to_string()))));
    }
    fn opened(&mut self, link: Res<MediaSource>) {
        let Some(t) = self.current() else { return };
        if self.player.is_none() { let send = self.send.clone(); self.player = Player::new(move |e| send(Msg::Player(e))).ok() }
        let (Ok(source), Some(p)) = (link, &self.player) else { return self.failed() };
        p.volume(self.lib.volume * self.gain());
        if p.open(&source, self.resume_at).is_err() { return self.failed() }
        let _ = p.describe(&t);
        self.hearing = Some(t.clone());
        self.loaded = Some(t.id.clone()); self.clock = (self.resume_at, self.now()); self.playing = true;
    }
    /// Stream links can expire: fetch a fresh one once, then move on.
    fn failed(&mut self) {
        if !self.retried { self.retried = true; let at = self.position(); return self.start(at, true) }
        self.say("Couldn't play this song");
        self.failures += 1;
        if self.failures < 3 && self.lib.index + 1 < self.lib.queue.len() { self.lib.index += 1; self.start(0.0, false) }
        else { self.silence(); self.resume_at = 0.0; self.loading = false }
    }
    fn toggle(&mut self) {
        let Some(t) = self.current() else { let list = self.shown(); return self.play(list, 0, None) };
        if self.loaded.as_ref() != Some(&t.id) { let at = self.resume_at; return self.start(at, false) }
        let (at, now) = (self.position(), self.now());
        self.clock = (at, now);
        self.playing = !self.playing;
        if let Some(p) = &self.player { if self.playing { p.play() } else { p.pause() } }
        if !self.playing { self.loading = false }
    }
    fn next(&mut self, asked: bool) {
        let n = self.lib.queue.len();
        if n == 0 { return }
        if self.runs_out() {
            let asked_for = self.current().is_some_and(|t| t.id == self.more.seed);
            // One more try when the music would stop otherwise
            if !asked_for || self.more.busy || self.more.failed && !asked {
                if !asked_for || !self.more.busy { self.ask_more() }
                self.more.go = true;
                if asked { self.say("Finding songs you might like…") }
                else { let at = self.duration; self.playing = false; self.loading = true; self.clock = (at, self.now()); if let Some(p) = &self.player { p.pause() } }
                return
            }
        }
        if asked || self.lib.repeat != 2 {
            let last = !(self.lib.shuffle && n > 1) && self.lib.index + 1 >= n;
            if !last || self.lib.repeat == 1 || asked { self.lib.index = self.following() }
            else { let at = self.duration; self.playing = false; self.clock = (at, self.now()); if let Some(p) = &self.player { p.pause() } return }
        }
        self.start(0.0, false)
    }
    /// Where "next" leads. Shuffle decides ahead of time, so the song can be prepared.
    fn following(&mut self) -> usize {
        let (i, n) = (self.lib.index, self.lib.queue.len());
        if !self.lib.shuffle || n < 2 { return if i + 1 < n { i + 1 } else { 0 } }
        let queue = &self.lib.queue;
        if self.pick.0 == queue[i].id { if let Some(j) = (0..n).find(|j| *j != i && queue[*j].id == self.pick.1) { return j } }
        let j = (i + 1 + random(n - 1)) % n;
        self.pick = (queue[i].id.clone(), queue[j].id.clone());
        j
    }
    /// Finding a song's link takes seconds, so the one that is needed next is looked up while there is time.
    fn look_ahead(&mut self) -> Option<f64> {
        if self.loading || self.lib.queue.is_empty() || self.loaded.is_some() && !self.playing { return None }
        let i = if self.loaded.is_some() { self.following() } else { self.lib.index };
        let (t, now) = (self.lib.queue.get(i)?.clone(), self.now());
        if self.ahead.0 != t.id { self.ahead = (t.id.clone(), now + 1.0, false) }
        if self.ahead.2 { return None }
        if now < self.ahead.1 { return Some(self.ahead.1) }
        self.ahead.2 = true;
        if self.loaded.as_ref() != Some(&t.id) { std::thread::spawn(move || net::stream(&t, false)); }
        None
    }
    fn previous(&mut self) {
        if self.position() > 3.0 || self.lib.index == 0 { self.seek(0.0) } else { self.lib.index -= 1; self.start(0.0, false) }
    }
    fn seek(&mut self, to: f64) {
        self.active = -2;
        if self.loaded.is_none() { self.resume_at = to; return }
        if let Some(p) = &self.player { p.seek(to) }
        self.clock = (to, self.now());
    }
    fn dequeue(&mut self, i: usize) {
        if i >= self.lib.queue.len() { return }
        let was = i == self.lib.index;
        self.lib.queue.remove(i);
        if i < self.lib.index || self.lib.index >= self.lib.queue.len() { self.lib.index = self.lib.index.saturating_sub(1) }
        if was { self.silence(); self.loading = false; self.resume_at = 0.0; self.start(0.0, false) }
        self.persist();
    }
    /// Moves a song to another place in the queue or in the open playlist.
    fn shift(&mut self, queue: bool, from: usize, to: usize) {
        let open = self.open.clone();
        let list = if queue { &mut self.lib.queue }
            else if let Some(p) = self.lib.playlists.iter_mut().find(|p| Some(p.name.as_str()) == open.as_deref()) { &mut p.tracks } else { return };
        if from >= list.len() || to >= list.len() { return }
        let t = list.remove(from);
        list.insert(to, t);
        if queue {
            let i = self.lib.index;
            self.lib.index = if i == from { to } else if from < i && to >= i { i - 1 } else if from > i && to <= i { i + 1 } else { i };
            self.follow = (self.queue_run, self.lib.index); // the list stays where it is
        }
        self.dirty = true;
    }
    /// The song under the mouse can be moved in the queue and in playlists.
    fn lift(&self, act: &Act) -> Option<Lift> {
        let (queue, at) = match act { Act::QueueRow(n) => (true, *n), Act::Row(n) if self.tab == Tab::Playlist && !self.searching() => (false, *n), _ => return None };
        let (y, top) = (self.ui.mouse.y, if queue { self.tops.1 } else { self.tops.0 });
        Some(Lift { queue, at, grab: y - top - at as f32 * 70.0, from: y, live: false })
    }
    /// The held song follows the mouse; near the ends of the list the list scrolls along.
    pub fn carry(&mut self) {
        let Drag::Lift(mut l) = self.drag else { return };
        let (y, now) = (self.ui.mouse.y, self.now());
        if !l.live {
            if (y - l.from).abs() < 6.0 { return }
            l.live = true; self.lifted_at = now;
        }
        let area = if l.queue { Area::Queue } else { Area::View };
        let Some(r) = self.ui.areas.iter().find(|a| a.1 == area).map(|a| a.0) else { self.drag = Drag::Lift(l); return };
        let (top, end) = if l.queue { (r.top + 40.0, r.bottom - 40.0) } else { (r.top + 150.0, self.bar_top - 60.0) };
        let past = if y < top { y - top } else if y > end { y - end } else { 0.0 };
        if past != 0.0 { let by = past.clamp(-60.0, 60.0) * 14.0 * (now - self.lifted_at).clamp(0.0, 0.05) as f32; self.scroll(area).by(by); self.ui.busy = true }
        self.lifted_at = now;
        let (n, first) = if l.queue { (self.queue.all.len(), self.tops.1) } else { (self.tracks.all.len(), self.tops.0) };
        let to = ((y - l.grab - first) / 70.0).round().clamp(0.0, n.saturating_sub(1) as f32) as usize;
        if to != l.at && n > 0 { self.shift(l.queue, l.at, to); l.at = to }
        self.drag = Drag::Lift(l);
    }

    // ---- Lyrics ----
    pub fn load_words(&mut self) {
        let Some(t) = self.current() else { return };
        if !self.full || self.words_for.as_ref() == Some(&t.id) { return }
        self.words_for = Some(t.id.clone()); self.words.clear(); self.active = -2; self.words_are = WordsAre::Loading; self.words_at = self.now();
        // The length is only known once the stream has loaded
        self.ask_words = Some(self.now() + 5.0);
    }
    pub fn new_words(&mut self) { self.active = -2; self.prints.clear(); self.boxes.0 = 0; self.words_at = self.now(); self.lined.jump(0.0) }

    // ---- Answers from other threads ----
    pub fn answer(&mut self, m: Msg) {
        match m {
            Msg::Found(run, found) if run == self.search_run => {
                match found { Ok(list) => { self.online = list; self.status = Status::Ready } Err(_) => self.status = Status::Offline }
                self.touch();
            }
            Msg::Stream(run, link) if run == self.load_run => self.opened(link),
            Msg::Lyrics(id, found) if self.words_for.as_ref() == Some(&id) => {
                match found {
                    Ok(w) => { self.words_are = if w.is_empty() { WordsAre::Missing } else { WordsAre::Ready }; self.words = w }
                    Err(_) => { self.words_for = None; self.words_are = WordsAre::Failed }
                }
                self.new_words();
            }
            Msg::Imported(found) => {
                let Some(Dialog::Import { busy, note }) = &mut self.dialog else { return };
                *busy = false;
                match found {
                    Ok(p) => self.add_list(p),
                    Err(e) => {
                        *note = if e.starts_with("Paste a") { "Paste a Spotify or YouTube playlist link" } else { "Couldn't import that playlist" };
                        self.ui.focus = TYPED; self.typed.anchor = 0; self.typed.caret = self.typed.text.len(); // ready to paste another one
                    }
                }
            }
            Msg::Image(url, big, image) => self.images.arrived(url, big, image),
            Msg::Player(e) => self.heard(e),
            Msg::Discord(s) => self.says = s,
            Msg::Radio(run, found) if run == self.more.run => self.more_arrived(found),
            Msg::Newer(found) => self.newer = found,
            Msg::Home(found) => self.home_arrived(found),
            Msg::Picked(save, Some(file)) => self.backup(save, &file),
            _ => {}
        }
    }
    fn heard(&mut self, e: Event) {
        match e {
            Event::PlayKey if !self.playing => self.toggle(),
            Event::PauseKey if self.playing => self.toggle(),
            Event::NextKey => self.next(true),
            Event::PreviousKey => self.previous(),
            _ if self.loaded.is_none() => {}
            Event::Playing => { self.failures = 0; self.loading = false; self.clock.1 = self.now() - 1.0 }
            Event::Waiting if self.playing => { let at = self.position(); self.clock = (at, self.now()); self.loading = true }
            Event::Seeked => self.active = -2,
            Event::Ended => self.next(false),
            Event::Failed => self.failed(),
            _ => {}
        }
    }
    /// Everything that waits for a moment in time. Returns when it wants to be asked again.
    pub fn tick(&mut self, now: f64) -> f64 {
        self.ui.now = now;
        if self.typing.is_some_and(|t| now >= t) { self.typing = None; if self.browsing() { self.find() } else { self.touch() } }
        if self.save_at.is_some_and(|t| now >= t) { self.save() }
        if self.playing && now >= self.position_at { self.position_at = now + 5.0; let at = self.position(); store::save_position(at) }
        if self.sleep_at.is_some_and(|t| now >= t) { self.sleep_at = None; if self.playing { self.toggle() } }
        if self.ask_words.is_some_and(|t| !self.loading || now >= t) {
            self.ask_words = None;
            if let Some(t) = self.current().filter(|t| self.words_for.as_ref() == Some(&t.id)) {
                self.position();
                let long = if self.loaded.is_some() { self.duration } else { 0.0 };
                self.work(move || { let found = net::lyrics(&t, long); Msg::Lyrics(t.id.clone(), found) });
            }
        }
        if self.playing && self.loaded.is_some() && self.runs_out() && self.current().is_some_and(|t| t.id != self.more.seed) { self.ask_more() }
        self.tell_discord();
        [self.look_ahead(), self.typing, self.save_at, self.playing.then_some(self.position_at), self.sleep_at, self.ask_words].into_iter().flatten().fold(f64::MAX, f64::min)
    }

    // ---- Discord ----
    /// Lets Discord know when the song, its place in time or the settings changed.
    fn tell_discord(&mut self) {
        let mut want = None;
        if self.lib.discord {
            // Until the next song has loaded the last one stays
            if self.loading { return }
            let song = self.current().filter(|_| self.playing).map(|track| {
                let at = (self.position() * 1000.0) as i64;
                let start = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as i64) - at;
                Song { track, start, end: (self.duration > 0.0).then(|| start + (self.duration * 1000.0) as i64) }
            });
            // The clocks of the player and the PC never agree to the millisecond
            if let (Some(new), Some(Want { song: Some(old) })) = (&song, &self.told) {
                if old.track.id == new.track.id && old.end.is_some() == new.end.is_some() && (old.start - new.start).abs() < 1500 { return }
            }
            want = Some(Want { song });
        }
        if want == self.told { return }
        let send = self.send.clone();
        let _ = self.discord.get_or_insert_with(|| discord::start(move |s| send(Msg::Discord(s)))).send(want.clone());
        self.told = want;
    }
    pub fn discord_note(&self) -> &'static str { if self.lib.discord { self.says } else { "Off" } }

    // ---- Dialogs ----
    fn show(&mut self, d: Dialog) {
        self.ui.focus = if matches!(d, Dialog::Import { .. }) { TYPED } else { 0 };
        self.ui.ring = false; self.typed.set(""); self.typed.blink = self.now(); self.sheet.jump(0.0);
        self.dialog = Some(d); self.dialog_open = true;
    }
    fn rename(&mut self) {
        let (name, Some(old)) = (self.typed.text.trim().to_string(), self.open.clone()) else { return };
        if name.is_empty() { return }
        if name == *old { return self.close_dialog() }
        if self.list(&name).is_some() { self.dialog = Some(Dialog::Rename("There is already a playlist with that name.")); return }
        if let Some(p) = self.lib.playlists.iter_mut().find(|p| p.name == *old) { p.name = name.clone() }
        self.open = Some(name.as_str().into());
        self.persist(); self.close_dialog();
    }
    fn backup(&mut self, save: bool, file: &std::path::Path) {
        if save {
            let saved = std::fs::write(file, store::export(&self.lib)).is_ok();
            return self.say(if saved { "Backup saved" } else { "Couldn't save the backup" })
        }
        let some = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        match std::fs::read(file).ok().and_then(|text| store::merge(&mut self.lib, &text)) {
            Some((0, 0)) => self.say("Everything in that backup is already here"),
            Some((songs, lists)) => { self.persist(); self.say(if lists == 0 { format!("Added {}", some(songs, "song")) } else { format!("Added {} and {}", some(songs, "song"), some(lists, "playlist")) }) }
            None => self.say("That file is not an Icetify backup"),
        }
    }
    pub fn close_dialog(&mut self) { self.dialog_open = false; self.ui.focus = 0 }
    fn add_to(&mut self, name: &str, t: Arc<Track>) {
        if self.list(name).is_none() { self.lib.playlists.push(Playlist { name: name.into(), ..Default::default() }) }
        if let Some(p) = self.lib.playlists.iter_mut().find(|p| p.name == name) { if !p.tracks.iter().any(|x| x.id == t.id) { p.tracks.push(t) } }
        self.persist(); self.close_dialog(); self.say(format!("Added to {name}"));
    }
    fn add_list(&mut self, mut p: Playlist) {
        let (base, mut n) = (p.name.clone(), 2);
        while self.lib.playlists.iter().any(|x| x.name == p.name) { p.name = format!("{base} ({n})"); n += 1 }
        let name: Arc<str> = p.name.as_str().into();
        self.lib.playlists.push(p);
        self.persist(); self.close_dialog(); self.go(Tab::Playlist, Some(name));
    }
    fn snowfall(&mut self) {
        self.flakes.clear();
        let r = || random(10_000) as f32 / 10_000.0;
        if self.lib.festive { for _ in 0..70 {
            self.flakes.push(Flake { x: r(), size: 3.0 + r() * 5.0, alpha: 0.35 + r() * 0.5, long: 8.0 + r() * 14.0, start: r() * 20.0 })
        } }
    }

    pub fn act(&mut self, act: Act) {
        match act {
            Act::None | Act::Seek(..) | Act::Volume(..) | Act::Band(..) | Act::Swipe | Act::Thumb(..) | Act::Search | Act::Type => {}
            Act::Minimize | Act::Maximize | Act::Quit => self.window.push(act),
            Act::Logo => {
                self.taps = if self.now() - self.taps.1 < 0.5 { (self.taps.0 + 1, self.now()) } else { (1, self.now()) };
                if self.taps.0 == 3 {
                    self.taps.0 = 0; self.lib.festive = !self.lib.festive;
                    self.persist(); self.snowfall(); self.say(if self.lib.festive { "Merry Christmas! 🎄" } else { "Christmas mode off" })
                }
            }
            Act::Go(tab) => self.go(tab, None),
            Act::OpenList(name) => self.go(Tab::Playlist, Some(name)),
            Act::Genre(i) => { self.genre = i; self.find() }
            Act::Clear => { self.search.set(""); self.search_run += 1; self.typing = None; self.ui.focus = SEARCH; self.status = Status::Ready; if self.browsing() { self.find() } else { self.touch() } }
            Act::Retry => self.find(),
            // Lists play in their order; anything else is followed by songs someone might like
            Act::Row(i) => {
                let list = self.shown();
                let alone = self.lib.autoplay && (self.browsing() || self.tab == Tab::Recent);
                if alone { if let Some(t) = list.get(i) { self.single(t.clone()) } } else if i < list.len() { self.play(list, i, None) }
            }
            Act::OpenMix(i) => if let Some(name) = self.taste.home.mixes.get(i).map(|m| m.name.as_str().into()) { self.go(Tab::Mix, Some(name)) },
            Act::PlayMix(i) => if let Some(list) = self.taste.home.mixes.get(i).map(|m| m.tracks.clone()) { self.play(list, 0, Some(false)) },
            Act::KeepMix => if let Some(m) = self.mix() { let p = Playlist { name: m.name.clone(), art: String::new(), tracks: m.tracks.clone() }; self.add_list(p); self.say("Saved to your playlists") },
            Act::Shelf(by) => { let (to, now) = ((self.shelf.goal + by).clamp(0.0, self.shelf.max), self.now()); self.shelf.glide(to, 0.45, now) }
            Act::NotForMe => if let Some(Dialog::Menu(t)) = &self.dialog {
                let t = t.clone();
                self.taste.dislike(&t, taste::clock()); self.taste.save();
                if self.hearing.as_ref().is_some_and(|h| h.id == t.id) { self.hearing = None }
                // It also leaves what is about to play
                let i = self.lib.index;
                let mut n = 0;
                self.lib.queue.retain(|q| { n += 1; n <= i + 1 || q.id != t.id });
                self.close_dialog(); self.persist(); self.say("Got it, you won't get that one again");
            },
            Act::PlayAll => { let list = self.shown(); self.play(list, 0, Some(false)) }
            Act::ShuffleAll => { let list = self.shown(); let i = random(list.len()); self.play(list, i, Some(true)) }
            Act::Heart(t) => {
                if self.liked(&t.id) { self.lib.favorites.retain(|x| x.id != t.id) } else { self.beat = (t.id.clone(), self.now()); self.lib.favorites.insert(0, t) }
                self.persist()
            }
            Act::Unlist(id) => {
                let open = self.open.clone();
                if let Some(p) = self.lib.playlists.iter_mut().find(|p| Some(p.name.as_str()) == open.as_deref()) { p.tracks.retain(|t| t.id != id) }
                self.persist()
            }
            Act::QueueRow(i) => { self.lib.index = i; self.start(0.0, false) }
            Act::Dequeue(i) => self.dequeue(i),
            Act::Shuffle => { self.lib.shuffle = !self.lib.shuffle; self.persist() }
            Act::Repeat => { self.lib.repeat = (self.lib.repeat + 1) % 3; self.persist() }
            Act::Toggle => self.toggle(), Act::Next => self.next(true), Act::Previous => self.previous(),
            Act::OpenFull => if !self.full && self.current().is_some() {
                self.full = true; self.full_at = self.now(); self.closing = None; self.new_words(); self.load_words(); self.ui.focus = 0;
            },
            Act::CloseFull => if self.full { self.full = false; self.closing = Some(self.now()) },
            Act::Sleep => {
                let left = self.sleep_at.map_or(0.0, |t| ((t - self.now()) / 60.0).ceil());
                self.sleep_at = [15.0, 30.0, 45.0, 60.0].into_iter().find(|m| *m > left).map(|m| self.now() + m * 60.0);
                match self.sleep_at { Some(t) => { let m = ((t - self.now()) / 60.0).round(); self.say(format!("Music stops in {m} minutes")) } None => self.say("Sleep timer off") }
            }
            Act::Style(s) => { self.lib.style = s.into(); self.persist(); let at = self.lined.pos; self.new_words(); self.lined.jump(at) }
            Act::Shift(by) => if let Some(t) = self.current() {
                let o = if by == 0.0 { 0.0 } else { self.offset() + by };
                self.lib.offsets.insert(t.id.clone(), o); self.persist();
                self.say(if o == 0.0 { "Lyrics are back in time".into() } else { format!("Lyrics {}s {}", o.abs(), if o > 0.0 { "earlier" } else { "later" }) })
            },
            Act::Line(at) => if self.loaded.is_some() { let to = (at - self.offset()).max(0.0); self.browse_until = 0.0; self.seek(to) },
            Act::RetryLyrics => self.load_words(),
            Act::ImportDialog => self.show(Dialog::Import { busy: false, note: PUBLIC }),
            Act::DeleteDialog => self.show(Dialog::Delete),
            Act::Settings => self.show(Dialog::Settings),
            Act::DiscordOn => { self.lib.discord = !self.lib.discord; self.says = "Connecting…"; self.persist() }
            Act::Equalizer => self.show(Dialog::Equalizer),
            Act::EqualizerOn => { self.lib.equalizer.on = !self.lib.equalizer.on; self.tune(); self.persist() }
            Act::Preset(i) => { let e = &mut self.lib.equalizer; e.bands = eq::PRESETS[i].1; e.on = true; self.tune(); self.persist() }
            Act::Custom => { let e = &mut self.lib.equalizer; e.bands = e.own; e.on = true; self.tune(); self.persist() }
            Act::Menu(t) => self.show(Dialog::Menu(t)),
            Act::CloseDialog => self.close_dialog(),
            Act::DeleteList => { let open = self.open.clone(); self.lib.playlists.retain(|p| Some(p.name.as_str()) != open.as_deref()); self.persist(); self.close_dialog(); self.go(Tab::Home, None) }
            Act::Import => if let Some(Dialog::Import { busy, .. }) = &mut self.dialog {
                let link = self.typed.text.trim().to_string();
                if *busy || link.is_empty() { return }
                if is_link(&link) { *busy = true; self.work(move || Msg::Imported(net::import(&link))) }
                else { self.add_list(Playlist { name: link, ..Default::default() }) }
            },
            Act::Autoplay => { self.lib.autoplay = !self.lib.autoplay; self.persist() }
            Act::Even => { self.lib.even = !self.lib.even; self.set_loudness(); self.persist() }
            Act::RenameDialog => if let Some(name) = self.open.clone() { self.show(Dialog::Rename("")); self.ui.focus = TYPED; self.typed.set(&name); self.typed.anchor = 0 },
            Act::Rename => self.rename(),
            Act::Export | Act::Restore => self.window.push(act),
            Act::Update => if let Some((_, page)) = &self.newer { net::open_page(page) },
            Act::Radio => if let Some(Dialog::Menu(t)) = &self.dialog { let t = t.clone(); self.close_dialog(); self.radio(t) },
            Act::PlayNext | Act::AddToQueue | Act::MoreFrom | Act::AddTo(_) | Act::Create => {
                let Some(Dialog::Menu(t)) = &self.dialog else { return };
                let t = t.clone();
                match act {
                    Act::PlayNext => { let i = if self.lib.queue.is_empty() { 0 } else { self.lib.index + 1 }; self.lib.queue.insert(i, t) }
                    Act::AddToQueue => self.lib.queue.push(t),
                    Act::MoreFrom => { self.search.set(&t.artist); self.find() }
                    Act::AddTo(name) => return self.add_to(&name, t),
                    _ => { let name = self.typed.text.trim().to_string(); return if !name.is_empty() { self.add_to(&name, t) } }
                }
                self.close_dialog(); self.persist();
            }
        }
    }

    // ---- Mouse ----
    fn top(&self) -> Option<(u64, Act)> { self.ui.hits.iter().rev().find(|h| h.rect.contains(self.ui.mouse)).filter(|h| !h.wall).map(|h| (h.id, h.act.clone())) }
    /// Returns false when nothing lies there, so the window may be dragged.
    pub fn press(&mut self, clicks: u32) -> bool {
        self.ui.find_hot(); self.ui.ring = false; self.ui.tip_since = f64::MAX;
        let Some((id, act)) = self.top() else { self.ui.focus = 0; return false };
        self.ui.down = id;
        let x = self.ui.mouse.x;
        self.ui.focus = match act { Act::Search => SEARCH, Act::Type => TYPED, Act::Clear => SEARCH, _ => 0 };
        match act {
            Act::Seek(from, w) => { self.drag = Drag::Seek(from, w) }
            Act::Volume(from, w) => { self.drag = Drag::Volume(from, w); self.drags() }
            Act::Band(n, _, _) if clicks == 2 => self.set_band(n, 0.0),
            Act::Band(n, top, h) => { self.drag = Drag::Band(n, top, h); self.drags() }
            Act::Swipe => self.drag = Drag::Swipe(x),
            Act::Thumb(a, long, room) => { let at = self.scroll(a).pos; self.drag = Drag::Thumb(a, self.ui.mouse.y, at, room / long) }
            Act::Search | Act::Type => {
                let from = self.ui.hits.iter().rev().find(|h| h.id == id).map_or(0.0, |h| h.rect.left) + if id == SEARCH { 22.0 } else { 16.0 };
                self.drag = Drag::Select(from); self.point(false);
                let Some(f) = self.typing_in() else { return true };
                f.ime.clear();
                if clicks == 2 { let (a, b) = (f.stop(false, true), f.stop(true, true)); f.anchor = a; f.caret = a + f.text[a..b].trim_end().len() }
                if clicks > 2 { f.anchor = 0; f.caret = f.text.len() }
            }
            Act::Row(_) | Act::QueueRow(_) => if let Some(l) = self.lift(&act) { self.drag = Drag::Lift(l) },
            _ => {}
        }
        true
    }
    fn point(&mut self, select: bool) {
        let Drag::Select(from) = self.drag else { return };
        let size = font(if self.ui.focus == SEARCH { 16.0 } else { 14.0 }, 400);
        let (x, now) = (self.ui.mouse.x, self.now());
        let Some((text, shift)) = self.typing_in().map(|f| (f.text.clone(), f.shift)) else { return };
        let to = self.ui.letter(&text, size, x - from + shift);
        if let Some(f) = self.typing_in() { f.go(to, select); f.blink = now }
    }
    pub fn seek_to(&self) -> Option<f32> { if let Drag::Seek(x, w) = self.drag { Some(((self.ui.mouse.x - x) / w).clamp(0.0, 1.0)) } else { None } }
    pub fn drags(&mut self) {
        let m = self.ui.mouse;
        match self.drag {
            Drag::Volume(x, w) => self.set_volume(((m.x - x) / w) as f64),
            Drag::Thumb(a, y, at, ratio) => self.scroll(a).jump(at + (m.y - y) / ratio),
            Drag::Select(_) => self.point(true),
            Drag::Lift(_) => self.carry(),
            Drag::Band(n, top, h) => { let db = eq::LOUD * (1.0 - 2.0 * ((m.y - top) / h) as f64); self.set_band(n, if db.abs() < 0.7 { 0.0 } else { db }) }
            _ => {}
        }
    }
    fn set_volume(&mut self, v: f64) {
        self.lib.volume = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        self.set_loudness();
        self.save_at = Some(self.now() + 0.4);
    }
    /// The volume someone chose, less what makes a loud song as loud as the others.
    pub fn gain(&self) -> f64 { match self.current() { Some(t) if self.lib.even => net::gain(&t.id), _ => 1.0 } }
    fn set_loudness(&self) { if let Some(p) = &self.player { p.volume(self.lib.volume * self.gain()) } }
    fn set_band(&mut self, n: usize, db: f64) {
        let e = &mut self.lib.equalizer;
        e.bands[n] = (db.clamp(-eq::LOUD, eq::LOUD) * 2.0).round() / 2.0;
        e.own = e.bands; e.on = true;
        self.tune();
        self.save_at = Some(self.now() + 0.4);
    }
    fn tune(&self) { eq::set(self.lib.equalizer.on, &self.lib.equalizer.bands) }
    pub fn release(&mut self) {
        self.ui.find_hot();
        let (down, drag) = (std::mem::take(&mut self.ui.down), std::mem::replace(&mut self.drag, Drag::None));
        match drag {
            Drag::Seek(x, w) => if self.duration > 0.0 && self.loaded.is_some() { let to = ((self.ui.mouse.x - x) / w).clamp(0.0, 1.0) as f64 * self.duration; self.seek(to) },
            Drag::Swipe(from) => {
                let by = self.ui.mouse.x - from;
                self.swiped = (by, self.now());
                if by.abs() > self.art_width / 4.0 { if by < 0.0 { self.next(true) } else { self.previous() } }
            }
            Drag::Lift(l) if l.live => {
                // It glides from where it was let go to its place
                let y = self.ui.mouse.y - l.grab - if l.queue { self.tops.1 } else { self.tops.0 };
                let now = self.now();
                self.sync();
                if l.queue { self.queue.settle(l.at, y, now) } else { self.tracks.settle(l.at, y, now) }
                self.persist();
            }
            Drag::None | Drag::Lift(_) => if let Some((id, act)) = self.top() { if id == down { self.act(act) } },
            _ => {}
        }
    }
    pub fn scroll(&mut self, a: Area) -> &mut Scroll {
        match a { Area::View => &mut self.view, Area::Places => &mut self.places, Area::Queue => &mut self.queued, Area::Lines => &mut self.lined, Area::Dialog => &mut self.sheet }
    }
    pub fn wheel(&mut self, by: f32) {
        let m = self.ui.mouse;
        let Some(area) = self.ui.areas.iter().rev().find(|a| a.0.contains(m)).map(|a| a.1) else { return };
        self.scroll(area).by(by);
        if area == Area::Lines { self.browse_until = self.now() + 3.0 }
    }

    // ---- Keyboard ----
    pub fn typing_in(&mut self) -> Option<&mut Field> { match self.ui.focus { SEARCH => Some(&mut self.search), TYPED if self.dialog_open => Some(&mut self.typed), _ => None } }
    pub fn typed(&mut self, text: &str) {
        let now = self.now();
        let Some(f) = self.typing_in() else { return };
        f.insert(text); f.ime.clear(); f.blink = now;
        if self.ui.focus == SEARCH { self.typed_search() }
    }
    pub fn key(&mut self, key: Key, ctrl: bool, shift: bool, clip: &mut dyn FnMut(Option<String>) -> Option<String>) {
        let now = self.now();
        self.ui.tip_since = f64::MAX;
        if key == Key::Escape {
            if self.dialog_open { self.close_dialog() } else if self.full { self.act(Act::CloseFull) } else { self.ui.focus = 0; self.ui.ring = false }
            return
        }
        if key == Key::Tab { return self.step_focus(!shift) }
        if self.typing_in().is_some() {
            if key == Key::Enter { return match self.dialog { Some(Dialog::Import { .. }) => self.act(Act::Import), Some(Dialog::Rename(_)) if self.dialog_open => self.act(Act::Rename), Some(Dialog::Menu(_)) if self.dialog_open => self.act(Act::Create), _ => {} } }
            let Some(f) = self.typing_in() else { return };
            f.blink = now;
            let before = f.text.len();
            let was = f.text.clone();
            match key {
                Key::Left if !shift && !ctrl && !f.range().is_empty() => { let to = f.range().start; f.go(to, false) }
                Key::Right if !shift && !ctrl && !f.range().is_empty() => { let to = f.range().end; f.go(to, false) }
                Key::Left => { let to = f.stop(false, ctrl); f.go(to, shift) }
                Key::Right => { let to = f.stop(true, ctrl); f.go(to, shift) }
                Key::Home => f.go(0, shift), Key::End => f.go(before, shift),
                Key::Backspace => f.erase(false, ctrl), Key::Delete => f.erase(true, ctrl),
                Key::Letter('a') if ctrl => { f.anchor = 0; f.caret = before }
                Key::Letter('c' | 'x') if ctrl => if !f.range().is_empty() { clip(Some(f.text[f.range()].to_string())); if key == Key::Letter('x') { f.insert("") } },
                Key::Letter('v') if ctrl => if let Some(t) = clip(None) { f.insert(&t) },
                _ => {}
            }
            if f.text != was && self.ui.focus == SEARCH { self.typed_search() }
            return
        }
        if self.ui.ring && self.ui.focus != 0 {
            let Some(act) = self.ui.hits.iter().find(|h| h.id == self.ui.focus).map(|h| h.act.clone()) else { self.ui.focus = 0; return };
            let side = match key { Key::Right | Key::Up => 1.0, Key::Left | Key::Down => -1.0, _ => 0.0 };
            match act {
                Act::Seek(..) if side != 0.0 && !ctrl => { let to = (self.position() + side * 5.0).clamp(0.0, self.duration); if self.loaded.is_some() { self.seek(to) } return }
                Act::Volume(..) if side != 0.0 && !ctrl => { let to = self.lib.volume + side as f64 * 0.05; return self.set_volume(to) }
                Act::Band(n, ..) if side != 0.0 && !ctrl => { let to = self.lib.equalizer.bands[n] + side as f64; return self.set_band(n, to) }
                Act::Row(_) | Act::QueueRow(_) if ctrl && (key == Key::Up || key == Key::Down) => {
                    let Some(l) = self.lift(&act) else { return };
                    let list = if l.queue { self.lib.queue.clone() } else { self.shown() };
                    let to = if key == Key::Up { l.at.checked_sub(1) } else { Some(l.at + 1).filter(|n| *n < list.len()) };
                    let Some(to) = to else { return };
                    self.shift(l.queue, l.at, to); self.persist();
                    self.ui.focus = id("row", (l.queue, to, list[l.at].id.as_str()));
                    return
                }
                Act::Seek(..) | Act::Volume(..) | Act::Band(..) | Act::Swipe => {}
                _ if key == Key::Enter || key == Key::Space => return self.act(act),
                _ => {}
            }
        }
        if self.dialog_open { return }
        match key {
            Key::Space => self.toggle(),
            Key::Right if ctrl => self.next(true), Key::Left if ctrl => self.previous(),
            Key::Up => self.nudge(-70.0), Key::Down => self.nudge(70.0), Key::PageUp => self.nudge(-500.0), Key::PageDown => self.nudge(500.0),
            Key::Home => self.nudge(-1e9), Key::End => self.nudge(1e9),
            _ => {}
        }
    }
    fn nudge(&mut self, by: f32) { if self.full { self.lined.by(by); self.browse_until = self.now() + 3.0 } else { self.view.by(by) } }
    fn step_focus(&mut self, on: bool) {
        let mut stops: Vec<(u64, Rect)> = vec![];
        for h in &self.ui.hits {
            if matches!(h.act, Act::CloseDialog) && h.rect.width() > 500.0 { stops.clear(); continue }
            if !h.wall && !matches!(h.act, Act::Swipe | Act::Thumb(..) | Act::Logo | Act::Line(_) | Act::Minimize | Act::Maximize | Act::Quit) { stops.push((h.id, h.rect)) }
        }
        if stops.is_empty() { return }
        let n = stops.len();
        let i = stops.iter().position(|s| s.0 == self.ui.focus).map_or(if on { 0 } else { n - 1 }, |i| (i + if on { 1 } else { n - 1 }) % n);
        self.ui.focus = stops[i].0; self.ui.ring = true;
        let now = self.now();
        if let Some(f) = self.typing_in() { f.anchor = 0; f.caret = f.text.len(); f.blink = now }
        // Brings half hidden rows into view
        let r = stops[i].1;
        if let Some((area, a)) = self.ui.areas.iter().rev().find(|a| a.0.contains(Point::new(r.center_x(), r.center_y()))).copied() {
            let (top, end) = if a == Area::View { (area.top + 110.0, area.bottom - 130.0) } else { (area.top + 10.0, area.bottom - 20.0) };
            let by = if r.top < top { r.top - top } else if r.bottom > end { r.bottom - end } else { 0.0 };
            if by != 0.0 { self.scroll(a).by(by + by.signum() * 60.0) }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { Escape, Tab, Enter, Space, Left, Right, Up, Down, Home, End, PageUp, PageDown, Backspace, Delete, Letter(char) }
