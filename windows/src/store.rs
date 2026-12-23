//! The library: favorites, playlists, queue and settings. Same file as the Electron version, so nothing is lost.
use crate::eq::Sound;
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Track { pub id: String, pub title: String, pub artist: String, pub art: String, pub explicit: bool }

pub type Tracks = Vec<Arc<Track>>;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Playlist { pub name: String, pub art: String, pub tracks: Tracks }

impl Playlist {
    pub fn cover(&self) -> &str {
        if !self.art.is_empty() { return &self.art }
        self.tracks.iter().find(|t| !t.art.is_empty()).map_or("", |t| &t.art)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Library {
    pub favorites: Tracks, pub recent: Tracks, pub playlists: Vec<Playlist>, pub queue: Tracks, pub index: usize,
    pub shuffle: bool, pub repeat: u8, pub volume: f64, pub style: String, pub offsets: BTreeMap<String, f64>,
    pub festive: bool, pub at: f64, pub discord: bool, pub equalizer: Sound,
    /// Whether similar songs follow the last one, and whether loud songs are turned down.
    pub autoplay: bool, pub even: bool,
}

impl Default for Library {
    fn default() -> Self {
        Library { favorites: vec![], recent: vec![], playlists: vec![], queue: vec![], index: 0, shuffle: false, repeat: 0,
            volume: 1.0, style: "Glow".into(), offsets: BTreeMap::new(), festive: false, at: 0.0, discord: false, equalizer: Sound::default(), autoplay: true, even: true }
    }
}

pub fn folder() -> PathBuf {
    let dir = std::env::var_os("ICETIFY_DATA").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Icetify"));
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load() -> Library {
    let file = folder().join("library.json");
    let Ok(text) = fs::read(&file) else { return Library::default() };
    let Some(mut lib) = serde_json::from_slice(&text).ok().filter(Value::is_object).map(|v| read(&v)) else {
        // Keep a damaged library instead of overwriting it
        let _ = fs::copy(&file, folder().join("library.json.damaged"));
        return Library::default()
    };
    if let Some(at) = fs::read_to_string(folder().join("position")).ok().and_then(|t| t.trim().parse().ok()) { lib.at = at }
    if lib.index >= lib.queue.len() { lib.index = 0 }
    lib
}

fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
pub fn tracks(v: &Value) -> Tracks {
    v.as_array().into_iter().flatten().filter(|t| !text(&t["id"]).is_empty()).map(|t| Arc::new(Track { id: text(&t["id"]), title: text(&t["title"]),
        artist: text(&t["artist"]), art: text(&t["art"]), explicit: t["explicit"].as_bool().unwrap_or(false) })).collect()
}
fn playlists(v: &Value) -> Vec<Playlist> {
    v.as_array().into_iter().flatten().map(|p| Playlist { name: text(&p["name"]), art: text(&p["art"]), tracks: tracks(&p["tracks"]) }).collect()
}

/// Favorites and playlists as a file the Android app reads too.
pub fn export(lib: &Library) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({ "icetify": 1, "favorites": lib.favorites, "playlists": lib.playlists })).unwrap_or_default()
}
/// Adds what is missing from such a file and removes nothing. Returns how many songs and playlists are new, or nothing for some other file.
pub fn merge(lib: &mut Library, file: &[u8]) -> Option<(usize, usize)> {
    let v: Value = serde_json::from_slice(file.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(file)).ok()?;
    if !v["favorites"].is_array() && !v["playlists"].is_array() { return None }
    let add = |to: &mut Tracks, new: Tracks| { let n = to.len(); for t in new { if !to.iter().any(|x| x.id == t.id) { to.push(t) } } to.len() - n };
    let (mut songs, mut lists) = (add(&mut lib.favorites, tracks(&v["favorites"])), 0);
    for p in playlists(&v["playlists"]) {
        if p.name.trim().is_empty() { continue }
        let i = lib.playlists.iter().position(|x| x.name == p.name).unwrap_or_else(|| {
            lists += 1;
            lib.playlists.push(Playlist { name: p.name.clone(), art: p.art.clone(), tracks: vec![] });
            lib.playlists.len() - 1
        });
        songs += add(&mut lib.playlists[i].tracks, p.tracks);
    }
    Some((songs, lists))
}

/// Takes whatever is usable, so one odd value never costs the whole library.
fn read(v: &Value) -> Library {
    let old = Library::default();
    Library {
        favorites: tracks(&v["favorites"]), recent: tracks(&v["recent"]), queue: tracks(&v["queue"]), index: v["index"].as_f64().unwrap_or(0.0) as usize,
        playlists: playlists(&v["playlists"]),
        shuffle: v["shuffle"].as_bool().unwrap_or(false), repeat: v["repeat"].as_f64().unwrap_or(0.0).clamp(0.0, 2.0) as u8,
        volume: v["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0), style: v["style"].as_str().map_or(old.style, str::to_string),
        offsets: v["offsets"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect(),
        festive: v["festive"].as_bool().unwrap_or(false), at: v["at"].as_f64().unwrap_or(0.0),
        discord: v["discord"].as_bool().unwrap_or(false), equalizer: Sound::read(&v["equalizer"]),
        autoplay: v["autoplay"].as_bool().unwrap_or(true), even: v["even"].as_bool().unwrap_or(true),
    }
}

pub fn save(lib: &Library) {
    let (file, part) = (folder().join("library.json"), folder().join("library.json.tmp"));
    if let Ok(text) = serde_json::to_vec(lib) {
        if fs::write(&part, text).is_ok() { let _ = fs::rename(part, file); }
    }
    save_position(lib.at);
}

/// The position changes all the time, so it is kept apart from the library.
pub fn save_position(at: f64) { let _ = fs::write(folder().join("position"), at.to_string()); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backups_add_what_is_missing() {
        let song = |id: &str| Arc::new(Track { id: id.into(), title: id.to_uppercase(), ..Default::default() });
        let list = |name: &str, ids: &[&str]| Playlist { name: name.into(), art: "x".into(), tracks: ids.iter().map(|i| song(i)).collect() };
        let ids = |t: &Tracks| t.iter().map(|t| t.id.clone()).collect::<Vec<_>>().join("");
        let old = Library { favorites: vec![song("a"), song("b")], playlists: vec![list("One", &["a", "c"]), list("Two", &["d"])], ..Default::default() };
        let file = export(&old);
        let mut new = Library::default();
        assert_eq!(merge(&mut new, &file), Some((5, 2)));
        assert_eq!((ids(&new.favorites), ids(&new.playlists[0].tracks), new.playlists[1].name.as_str(), new.playlists[1].art.as_str()), ("ab".into(), "ac".into(), "Two", "x"));
        assert_eq!(merge(&mut new, &file), Some((0, 0)));
        let mut other = Library { favorites: vec![song("b"), song("z")], playlists: vec![list("One", &["y", "a"])], ..Default::default() };
        assert_eq!(merge(&mut other, &file), Some((3, 1)));
        assert_eq!((ids(&other.favorites), ids(&other.playlists[0].tracks), other.playlists.len()), ("bza".into(), "yac".into(), 2));
        for wrong in [&b"{}"[..], b"[]", b"not json", b"\"text\"", b""] { assert_eq!(merge(&mut other, wrong), None); }
        assert_eq!(merge(&mut other, "\u{feff}{\"favorites\":[{\"id\":\"q\"},{\"title\":\"no id\"}]}".as_bytes()), Some((1, 0)));
    }
    #[test]
    fn odd_values_are_forgiven() {
        let v = serde_json::json!({ "favorites": [{ "id": "a", "title": "A", "artist": null, "explicit": null }, { "title": "no id" }], "index": 3, "repeat": 9,
            "volume": null, "playlists": [{ "name": "P", "tracks": [{ "id": "b" }] }], "offsets": { "a": 0.5, "b": null }, "equalizer": { "on": true, "bands": [3, null, 99] } });
        let l = read(&v);
        assert_eq!((l.favorites.len(), l.favorites[0].title.as_str(), l.repeat, l.volume, l.playlists[0].tracks.len(), l.offsets.len()), (1, "A", 2, 1.0, 1, 1));
        assert_eq!((l.equalizer.on, l.equalizer.bands[..4].to_vec(), l.equalizer.own), (true, vec![3.0, 0.0, 12.0, 0.0], [0.0; 10]));
        let again = read(&serde_json::to_value(&l).unwrap());
        assert!(again.autoplay && again.even);
        assert_eq!((again.favorites, again.index, again.style, again.equalizer), (l.favorites, l.index, l.style, l.equalizer));
    }
}
