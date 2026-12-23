//! Learns what someone likes from what they play, skip and heart, and picks songs from it. All of that stays on this computer.
//! The Android app does the same in Taste.kt.
use crate::store::{folder, tracks, Library, Track, Tracks};
use serde::Serialize;
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, fs, sync::Arc, time::{SystemTime, UNIX_EPOCH}};

/// A song that was played: how often to the end, how often it was skipped, and when last. Old plays slowly fade.
#[derive(Clone, Debug, Serialize)]
pub struct Heard { pub track: Arc<Track>, pub plays: f64, pub skips: f64, pub at: f64 }
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Mix { pub name: String, pub note: String, pub tracks: Tracks }
/// What the home page shows, and when it was made.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Home { pub made: f64, pub mixes: Vec<Mix>, pub songs: Tracks }
#[derive(Clone, Default, Serialize)]
pub struct Taste { pub heard: Vec<Heard>, pub home: Home }

const MOST: usize = 600;
const FRESH: f64 = 6.0 * 3600.0;
const DAY: f64 = 86400.0;
pub fn clock() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64()) }
fn fade(n: f64, since: f64) -> f64 { n * 0.5f64.powf(since.max(0.0) / (60.0 * DAY)) }

/// The same song often exists several times, with "(feat. …)" or "[Official Video]" behind its name.
pub fn key(t: &Track) -> String {
    let title = t.title.to_lowercase();
    let end = title.char_indices().skip(1).find(|(_, c)| matches!(c, '(' | '[')).map_or(title.len(), |c| c.0);
    format!("{}|{}", title[..end].trim(), artists(&t.artist).first().map_or("", |a| a.as_str()))
}
/// Everyone who plays on a song, in small letters.
pub fn artists(names: &str) -> Vec<String> {
    names.to_lowercase().replace(" feat. ", ",").replace(" & ", ",").replace(" x ", ",").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}
/// The name that stands first, unless the whole of it is one band like "Earth, Wind & Fire".
fn lead(names: &str, all: &HashSet<&str>) -> String {
    let end = [names.find(" & "), names.find(", ")].into_iter().flatten().min().unwrap_or(names.len());
    if all.contains(&names[..end]) || names.matches([',', '&']).count() > 2 { names[..end].into() } else { names.into() }
}

impl Taste {
    pub fn load() -> Taste { fs::read(folder().join("taste.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).map_or_else(Taste::default, |v| Taste::read(&v)) }
    fn read(v: &Value) -> Taste {
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let (text, number) = (|v: &Value| v.as_str().unwrap_or("").to_string(), |v: &Value| v.as_f64().unwrap_or(0.0));
        let heard = list(&v["heard"]).iter().filter_map(|h| Some(Heard { track: tracks(&Value::Array(vec![h["track"].clone()])).pop()?, plays: number(&h["plays"]), skips: number(&h["skips"]), at: number(&h["at"]) })).collect();
        let home = &v["home"];
        let mixes = list(&home["mixes"]).iter().map(|m| Mix { name: text(&m["name"]), note: text(&m["note"]), tracks: tracks(&m["tracks"]) }).filter(|m| !m.tracks.is_empty()).collect();
        Taste { heard, home: Home { made: number(&home["made"]), mixes, songs: tracks(&home["songs"]) } }
    }
    pub fn save(&self) {
        let (file, part) = (folder().join("taste.json"), folder().join("taste.json.tmp"));
        if serde_json::to_vec(self).is_ok_and(|text| fs::write(&part, text).is_ok()) { let _ = fs::rename(part, file); }
    }
    fn entry(&mut self, t: &Arc<Track>, now: f64) -> &mut Heard {
        let k = key(t);
        let mut h = match self.heard.iter().position(|h| key(&h.track) == k) { Some(i) => self.heard.remove(i), None => Heard { track: t.clone(), plays: 0.0, skips: 0.0, at: now } };
        (h.plays, h.skips, h.at) = (fade(h.plays, now - h.at), fade(h.skips, now - h.at), now);
        self.heard.insert(0, h);
        self.heard.truncate(MOST);
        &mut self.heard[0]
    }
    /// Someone moved on after this many seconds of a song. Returns whether that says anything.
    pub fn listened(&mut self, t: &Arc<Track>, seconds: f64, long: f64, now: f64) -> bool {
        let part = if long > 0.0 { seconds / long } else { 0.0 };
        if part >= 0.5 || seconds >= 120.0 { self.entry(t, now).plays += 1.0 }
        else if seconds < 30.0 && part < 0.3 { self.entry(t, now).skips += 1.0 }
        else { return false }
        true
    }
    /// "Not for me": the song is never picked again.
    pub fn dislike(&mut self, t: &Arc<Track>, now: f64) {
        let h = self.entry(t, now);
        (h.plays, h.skips) = (0.0, 1000.0);
        let k = key(t);
        self.home.songs.retain(|s| key(s) != k);
        for m in &mut self.home.mixes { m.tracks.retain(|s| key(s) != k) }
    }
    pub fn stale(&self, now: f64) -> bool { !(0.0..FRESH).contains(&(now - self.home.made)) || self.home.songs.is_empty() }
}

/// How much someone likes songs and artists, from everything the app knows. Below zero is dislike.
#[derive(Default)]
pub struct Likes { songs: HashMap<String, (Arc<Track>, f64)>, artists: HashMap<String, f64>, top: f64, lately: HashSet<String>, plays: Vec<Arc<Track>> }
impl Likes {
    pub fn new(lib: &Library, taste: &Taste, now: f64) -> Likes {
        let mut l = Likes::default();
        for (i, t) in lib.favorites.iter().enumerate() { l.add(t, 3.0 + 1.0 / (1.0 + i as f64 / 5.0)) } // new ones come first
        for p in &lib.playlists { for t in &p.tracks { l.add(t, 1.0) } }
        for t in &lib.recent { l.add(t, 0.3) }
        for h in &taste.heard { let ago = now - h.at; l.add(&h.track, fade(h.plays, ago).min(8.0) - 1.5 * fade(h.skips, ago)) }
        l.lately = lib.recent.iter().take(20).map(|t| key(t)).collect();
        for v in l.artists.values_mut() { *v = v.signum() * v.abs().ln_1p() }
        l.top = l.artists.values().copied().fold(1.0, f64::max);
        let mut often: Vec<_> = taste.heard.iter().map(|h| (fade(h.plays, now - h.at) - fade(h.skips, now - h.at), &h.track)).filter(|h| h.0 > 1.4).collect();
        often.sort_by(|a, b| b.0.total_cmp(&a.0));
        l.plays = often.into_iter().map(|h| h.1.clone()).collect();
        l
    }
    fn add(&mut self, t: &Arc<Track>, by: f64) {
        self.songs.entry(key(t)).or_insert_with(|| (t.clone(), 0.0)).1 += by;
        for (i, a) in artists(&t.artist).into_iter().enumerate() { *self.artists.entry(a).or_default() += if i == 0 { by } else { by / 2.0 } }
    }
    fn song(&self, t: &Track) -> f64 { self.songs.get(&key(t)).map_or(0.0, |s| s.1) }
    /// From about -1 to 1.
    fn artist(&self, t: &Track) -> f64 { artists(&t.artist).iter().map(|a| self.artists.get(a).copied().unwrap_or(0.0)).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| if v.abs() > m.abs() { v } else { m }))).unwrap_or(0.0) / self.top }
    /// The best liked songs, each by someone else. `turn` changes the order a little, so every day is different.
    pub fn seeds(&self, n: usize, turn: u64) -> Tracks {
        let mut all: Vec<_> = self.songs.values().filter(|s| s.1 > 0.0).map(|s| (s.1.ln_1p() + self.artist(&s.0) + luck(&s.0.id, turn) * 1.2, &s.0)).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let mut seen = HashSet::new();
        all.into_iter().filter(|s| seen.insert(artists(&s.1.artist).into_iter().next())).take(n).map(|s| s.1.clone()).collect()
    }
    /// The best of the candidates, best first, without the same artist all the time. Songs that were skipped a lot never come.
    fn best(&self, from: Vec<(Arc<Track>, f64)>, n: usize) -> Tracks {
        let mut seen = HashSet::new();
        let mut left: Vec<(Arc<Track>, f64, Vec<String>)> = from.into_iter().filter(|(t, _)| self.song(t) > -1.0 && seen.insert(key(t)))
            .map(|(t, s)| { let s = s + 0.5 * self.artist(&t) - if self.lately.contains(&key(&t)) { 0.6 } else { 0.0 }; let a = artists(&t.artist); (t, s, a) }).collect();
        let mut out: Vec<(Arc<Track>, Vec<String>)> = vec![];
        while out.len() < n && !left.is_empty() {
            let near = &out[out.len().saturating_sub(4)..];
            let worth = |c: &(Arc<Track>, f64, Vec<String>)| c.1 - near.iter().filter(|o| o.1.iter().any(|a| c.2.contains(a))).count() as f64 * 0.35;
            let mut best = (0, f64::MIN);
            for (i, c) in left.iter().enumerate() { let w = worth(c); if w > best.1 { best = (i, w) } }
            let (t, _, a) = left.remove(best.0);
            out.push((t, a));
        }
        out.into_iter().map(|o| o.0).collect()
    }
    /// What plays after a song that belongs to no list: songs that go with it, the ones someone likes first.
    pub fn follow(&self, seed: &Track, similar: Tracks, home: &[Arc<Track>]) -> Tracks {
        let (seed, n) = (key(seed), similar.len().max(1) as f64);
        let near: HashSet<String> = similar.iter().flat_map(|t| artists(&t.artist)).collect();
        // Without a real radio, on some connections, all similar songs are by the same few people
        let few = near.len() < 6;
        let mut all: Vec<_> = similar.into_iter().enumerate().map(|(i, t)| (t, 1.0 - i as f64 / n)).collect();
        if !all.is_empty() { all.extend(home.iter().map(|t| (t.clone(), if artists(&t.artist).iter().any(|a| near.contains(a)) { 0.6 } else if few { 0.45 } else { -0.2 }))) }
        all.retain(|c| key(&c.0) != seed);
        self.best(all, 25)
    }
}
/// A number from 0 to 1 that is always the same for a song on one day.
fn luck(id: &str, turn: u64) -> f64 {
    let h = id.bytes().fold(0xCBF29CE484222325 ^ turn.wrapping_mul(0x9E3779B97F4A7C15), |h, b| (h ^ b as u64).wrapping_mul(0x100000001B3));
    ((h ^ h >> 29).wrapping_mul(0xBF58476D1CE4E5B9) >> 40) as f64 / (1u64 << 24) as f64
}

/// Puts the home page together. `radio` finds songs similar to one; it is asked for several at the same time.
/// Returns nothing when there is no connection, and an empty page when there is nothing to go by yet.
pub fn build(l: &Likes, now: f64, radio: impl Fn(&Track) -> Option<Tracks> + Sync) -> Option<Home> {
    let turn = (now / FRESH) as u64;
    let seeds = l.seeds(6, turn);
    if seeds.is_empty() { return Some(Home { made: now, ..Default::default() }) }
    let found: Vec<(Arc<Track>, Tracks)> = std::thread::scope(|s| {
        let asked: Vec<_> = seeds.iter().map(|t| { let radio = &radio; s.spawn(move || radio(t)) }).collect();
        seeds.iter().cloned().zip(asked).filter_map(|(t, a)| Some((t, a.join().ok()??))).filter(|f| !f.1.is_empty()).collect()
    });
    if found.is_empty() { return None }
    // Songs that go well with several favorites count more
    let mut all: HashMap<String, (Arc<Track>, f64)> = HashMap::new();
    for (_, list) in &found { for (i, t) in list.iter().enumerate() { all.entry(key(t)).or_insert_with(|| (t.clone(), luck(&t.id, turn) * 0.3)).1 += 0.5 - 0.4 * i as f64 / list.len() as f64 } }
    let mut new: Vec<_> = all.into_iter().filter(|(k, _)| !l.songs.contains_key(k)).map(|s| s.1).collect();
    new.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    let songs = l.best(new.clone(), 20);
    let (mut mixes, shown): (Vec<Mix>, HashSet<String>) = (vec![], songs.iter().map(|t| key(t)).collect());

    let mut loved: Vec<_> = l.songs.values().filter(|s| s.1 >= 1.0).map(|s| (s.0.clone(), s.1.ln_1p() / 3.0 + luck(&s.0.id, turn))).collect();
    loved.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    if loved.len() >= 4 {
        let (mut a, mut b) = (l.best(loved, 15).into_iter(), l.best(new.iter().filter(|c| !shown.contains(&key(&c.0))).cloned().collect(), 15).into_iter());
        let mut tracks = vec![];
        loop { let two = [a.next(), b.next()]; if two.iter().all(|t| t.is_none()) { break } tracks.extend(two.into_iter().flatten()) }
        mixes.push(Mix { name: "Your mix".into(), note: "What you love, and what goes with it".into(), tracks });
    }
    let names: HashSet<&str> = found.iter().flat_map(|f| f.1.iter()).chain(l.songs.values().map(|s| &s.0)).map(|t| t.artist.as_str()).collect();
    for (seed, list) in found.iter().take(4) {
        let who = lead(&seed.artist, &names);
        let (k, n) = (key(seed), list.len() as f64);
        let mut tracks = vec![seed.clone()];
        tracks.extend(l.best(list.iter().enumerate().filter(|(_, t)| key(t) != k).map(|(i, t)| (t.clone(), 1.0 - 0.7 * i as f64 / n + luck(&t.id, turn) * 0.2)).collect(), 24));
        let mut others: Vec<String> = vec![];
        for t in &tracks { let o = lead(&t.artist, &names); if o != who && !o.is_empty() && !artists(&t.artist).contains(&who.to_lowercase()) && !others.contains(&o) { others.push(o) } }
        let note = match &others[..] { [] => "Songs that go with it".into(), [a] => format!("With {a}"), [a, b, ..] => format!("With {a} and {b}") };
        if tracks.len() >= 6 && !who.is_empty() { mixes.push(Mix { name: format!("{who} mix"), note, tracks }) }
    }
    if l.plays.len() >= 5 { mixes.insert(1.min(mixes.len()), Mix { name: "On repeat".into(), note: "What you play the most".into(), tracks: l.plays.iter().take(30).cloned().collect() }) }
    let strange = l.best(new.into_iter().filter(|c| !artists(&c.0.artist).iter().any(|a| l.artists.contains_key(a))).collect(), 25);
    if strange.len() >= 8 { mixes.push(Mix { name: "New to you".into(), note: "Artists you haven't played here yet".into(), tracks: strange }) }
    Some(Home { made: now, mixes, songs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Playlist;
    const NOW: f64 = 1.8e9;
    fn song(title: &str, artist: &str) -> Arc<Track> { Arc::new(Track { id: format!("{title}/{artist}"), title: title.into(), artist: artist.into(), ..Default::default() }) }
    fn place(l: &Tracks, title: &str) -> usize { l.iter().position(|t| t.title == title).unwrap_or(999) }

    #[test]
    fn songs_and_artists_are_recognized() {
        assert_eq!(key(&song("Stay (feat. Someone) [Live]", "A & B")), key(&song("stay", "a")));
        assert_ne!(key(&song("Stay", "A")), key(&song("Stay", "B")));
        assert_eq!(key(&song("(I Can't) Go", "A")), "(i can't) go|a");
        let all: HashSet<&str> = ["Earth, Wind & Fire", "Justin", "Kid"].into();
        assert_eq!([lead("Earth, Wind & Fire", &all), lead("Kid & Justin", &all), lead("Solo", &all), lead("A, B, C & D", &all)], ["Earth, Wind & Fire", "Kid", "Solo", "A"]);
    }
    #[test]
    fn listening_teaches() {
        let (mut t, a) = (Taste::default(), song("A", "X"));
        assert!(t.listened(&a, 190.0, 200.0, NOW) && t.listened(&a, 5.0, 200.0, NOW) && !t.listened(&a, 60.0, 200.0, NOW) && t.listened(&a, 130.0, 900.0, NOW));
        assert_eq!((t.heard.len(), t.heard[0].plays, t.heard[0].skips), (1, 2.0, 1.0));
        t.listened(&a, 190.0, 200.0, NOW + 60.0 * DAY);
        assert_eq!((t.heard[0].plays, t.heard[0].skips), (2.0, 0.5));
        for i in 0..700 { t.listened(&song(&i.to_string(), "Y"), 200.0, 200.0, NOW); }
        assert_eq!(t.heard.len(), MOST);
        let again = Taste::read(&serde_json::to_value(&t).unwrap());
        assert_eq!((again.heard.len(), again.heard[3].plays, &again.heard[3].track), (MOST, 1.0, &t.heard[3].track));
    }
    #[test]
    fn liked_artists_come_first_and_skipped_songs_never() {
        let (lib, mut taste) = (Library { favorites: vec![song("F1", "Liked"), song("F2", "Liked")], ..Default::default() }, Taste::default());
        let bad = song("Bad", "Else");
        for _ in 0..3 { taste.listened(&bad, 3.0, 200.0, NOW); }
        let similar: Tracks = (0..12).map(|i| song(&format!("S{i}"), &format!("Other {i}"))).chain([song("L", "Liked"), bad]).collect();
        let l = Likes::new(&lib, &taste, NOW);
        let next = l.follow(&song("Seed", "Z"), similar.clone(), &[]);
        assert!(place(&next, "L") < 7 && place(&next, "Bad") == 999 && place(&next, "S0") < 2, "{next:?}");
        // Someone new gets them in their order
        let plain = Likes::new(&Library::default(), &Taste::default(), NOW).follow(&similar[0], similar.clone(), &[]);
        assert_eq!((place(&plain, "S0"), place(&plain, "S1"), place(&plain, "S5"), plain.len()), (999, 0, 4, 13));
        taste.dislike(&song("S1", "Other 1"), NOW);
        assert_eq!(place(&Likes::new(&lib, &taste, NOW).follow(&song("Seed", "Z"), similar, &[]), "S1"), 999);
    }
    #[test]
    fn one_artist_does_not_take_over() {
        let similar: Tracks = (0..10).map(|i| song(&format!("A{i}"), "One")).chain((0..10).map(|i| song(&format!("B{i}"), &format!("P{i}")))).collect();
        let next = Likes::new(&Library::default(), &Taste::default(), NOW).follow(&song("Seed", "Z"), similar, &[]);
        assert!(next[..8].iter().filter(|t| t.artist == "One").count() <= 5, "{next:?}");
    }
    #[test]
    fn a_home_page_from_what_is_liked() {
        let lib = Library { favorites: (0..5).map(|i| song(&format!("F{i}"), &format!("Star {i}"))).collect(), playlists: vec![Playlist { tracks: vec![song("P", "Star 1")], ..Default::default() }], ..Default::default() };
        let mut taste = Taste::default();
        for i in 0..6 { for _ in 0..3 { taste.listened(&song(&format!("O{i}"), "Often"), 200.0, 200.0, NOW); } }
        let radio = |t: &Track| Some((0..30).map(|i| song(&format!("{} {i}", t.artist), &format!("Band {}", i % 12))).chain([song("F1", "Star 1")]).collect());
        let l = Likes::new(&lib, &taste, NOW);
        let h = build(&l, NOW, radio).unwrap();
        let names: Vec<_> = h.mixes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!((names[0], names[1], *names.last().unwrap(), names.len(), h.songs.len()), ("Your mix", "On repeat", "New to you", 7, 20));
        assert!(names[2].ends_with(" mix") && h.mixes[2].note.starts_with("With Band") && h.mixes[2].tracks.len() == 25);
        assert!(!h.songs.iter().any(|t| t.title == "F1") && h.mixes[0].tracks.iter().any(|t| t.title.starts_with('F')));
        assert!(h.mixes.iter().all(|m| m.tracks.iter().map(|t| key(t)).collect::<HashSet<_>>().len() == m.tracks.len()), "no song twice");
        assert_eq!(build(&l, NOW, radio), Some(h.clone()), "the same day gives the same page");
        assert_eq!(build(&l, NOW, |_| None), None);
        assert_eq!(build(&Likes::default(), NOW, radio).map(|h| h.songs.len()), Some(0));
        let (mut taste, k) = (Taste { heard: vec![], home: h }, |t: &Taste| t.home.songs[0].clone());
        let gone = k(&taste);
        taste.dislike(&gone, NOW);
        assert!(k(&taste) != gone && !taste.stale(NOW + 60.0) && taste.stale(NOW + 7.0 * 3600.0));
    }
}
