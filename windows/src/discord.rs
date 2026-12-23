//! "Listening to Icetify" on Discord. Talks to the Discord app on this PC through its local pipe, so no login or SDK is needed.
use crate::store::Track;
use serde_json::{json, Value};
use std::{fs::{File, OpenOptions}, io::{Read, Write}, os::windows::io::AsRawHandle, sync::{mpsc::*, Arc}, time::Duration};
use windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};

/// Start and end are in milliseconds since 1970.
#[derive(Clone, Debug, PartialEq)]
pub struct Song { pub track: Arc<Track>, pub start: i64, pub end: Option<i64> }
#[derive(Clone, Debug, PartialEq)]
pub struct Want { pub song: Option<Song> }

/// Icetify at discord.com/developers. Not a secret: every Discord client gets to see it.
const APP: &str = "1584943143709839445";

pub const SHOWING: &str = "Showing on Discord";
pub const NOTHING: &str = "Nothing playing";
pub const CLOSED: &str = "Open Discord on this PC to show your songs";
pub const UNKNOWN: &str = "Discord doesn't know Icetify anymore";
pub const REFUSED: &str = "Discord didn't accept this song";

/// Runs until the sender is gone. Sending None disconnects, which also clears the status.
pub fn start(tell: impl Fn(&'static str) + Send + 'static) -> Sender<Option<Want>> {
    let (send, get) = channel();
    std::thread::spawn(move || {
        let (mut want, mut link): (Option<Want>, Option<Link>) = (None, None);
        // While a song is on, look now and then whether Discord was closed or opened. Otherwise sleep.
        let (mut watch, mut said) = (false, "");
        loop {
            match if watch { get.recv_timeout(Duration::from_secs(10)) } else { get.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                Ok(w) => { want = w; said = ""; while let Ok(w) = get.recv_timeout(Duration::from_millis(800)) { want = w } } // skipping through songs sends one update
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let Some(w) = &want else { link = None; watch = false; continue };
            let done = update(&mut link, w);
            if done.is_err() { link = None }
            watch = w.song.is_some() && done != Err(UNKNOWN);
            let now = done.unwrap_or_else(|e| e);
            if said != now { said = now; tell(now) }
        }
    });
    send
}

fn update(link: &mut Option<Link>, want: &Want) -> Result<&'static str, &'static str> {
    if link.as_ref().is_some_and(|l| !l.alive()) { *link = None }
    if link.is_none() {
        if want.song.is_none() { return Ok(NOTHING) }
        *link = Some(Link::open()?);
    }
    let Some(l) = link else { return Err(CLOSED) };
    if l.shown != want.song {
        l.show(want.song.as_ref())?;
        l.shown = want.song.clone();
    }
    Ok(if want.song.is_some() { SHOWING } else { NOTHING })
}

struct Link { pipe: File, shown: Option<Song>, count: u32 }
impl Link {
    fn open() -> Result<Link, &'static str> {
        let open = |path: &str| OpenOptions::new().read(true).write(true).open(path).ok();
        #[cfg(feature = "driver")] let test = std::env::var("ICETIFY_DISCORD").ok();
        #[cfg(not(feature = "driver"))] let test: Option<String> = None;
        let pipe = match test { Some(path) => open(&path), None => (0..10).find_map(|i| open(&format!(r"\\.\pipe\discord-ipc-{i}"))) };
        let mut link = Link { pipe: pipe.ok_or(CLOSED)?, shown: None, count: 0 };
        link.write(0, &json!({ "v": 1, "client_id": APP }))?;
        match link.read()? { (1, _) => Ok(link), (_, v) if v["code"] == 4000 => Err(UNKNOWN), _ => Err(CLOSED) }
    }
    fn alive(&self) -> bool { unsafe { PeekNamedPipe(HANDLE(self.pipe.as_raw_handle()), None, 0, None, None, None) }.is_ok() }
    fn show(&mut self, song: Option<&Song>) -> Result<(), &'static str> {
        self.count += 1;
        let nonce = self.count.to_string();
        self.write(1, &json!({ "cmd": "SET_ACTIVITY", "nonce": nonce, "args": { "pid": std::process::id(), "activity": song.map(activity) } }))?;
        loop {
            match self.read()? {
                (1, v) if v["nonce"] == nonce.as_str() => return if v["evt"] == "ERROR" { Err(REFUSED) } else { Ok(()) },
                (2, _) => return Err(CLOSED),
                (3, v) => self.write(4, &v)?, // ping, pong
                _ => {}
            }
        }
    }
    /// Every message is its kind, its length and JSON, and has to arrive in one piece.
    fn write(&mut self, kind: u32, v: &Value) -> Result<(), &'static str> {
        let text = v.to_string();
        let mut out = [kind.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
        out.extend(text.as_bytes());
        self.pipe.write_all(&out).map_err(|_| CLOSED)
    }
    fn read(&mut self) -> Result<(u32, Value), &'static str> {
        let mut number = || { let mut b = [0; 4]; self.pipe.read_exact(&mut b).map(|_| u32::from_le_bytes(b)).map_err(|_| CLOSED) };
        let (kind, long) = (number()?, number()?);
        if long > 1 << 20 { return Err(CLOSED) }
        let mut text = vec![0; long as usize];
        self.pipe.read_exact(&mut text).map_err(|_| CLOSED)?;
        Ok((kind, serde_json::from_slice(&text).unwrap_or_default()))
    }
}

fn activity(song: &Song) -> Value {
    // Discord wants 2 to 128 characters; a space without width fills up short names
    let field = |s: &str| { let mut s: String = s.chars().take(128).collect(); while s.chars().count() < 2 { s.push('\u{200b}') } s };
    let t = &song.track;
    // 2 is "Listening to"; the other 2 puts the song instead of the app's name next to the user's name
    let mut a = json!({ "type": 2, "status_display_type": 2, "details": field(&t.title), "timestamps": { "start": song.start } });
    let artist = t.artist.trim_end_matches(" - Topic");
    if !artist.is_empty() { a["state"] = field(artist).into() }
    if let Some(end) = song.end { a["timestamps"]["end"] = end.into() }
    if t.art.starts_with("https://") && t.art.len() <= 256 { a["assets"] = json!({ "large_image": t.art }) }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str, artist: &str, art: &str, end: Option<i64>) -> Value {
        activity(&Song { track: Arc::new(Track { title: title.into(), artist: artist.into(), art: art.into(), ..Default::default() }), start: 1000, end })
    }
    #[test]
    fn songs_fit_discord() {
        assert_eq!(song("Space Song", "Beach House - Topic", "https://a/b", Some(5000)), json!({ "type": 2, "status_display_type": 2, "details": "Space Song",
            "timestamps": { "start": 1000, "end": 5000 }, "state": "Beach House", "assets": { "large_image": "https://a/b" } }));
        let odd = song("X", "", "http://127.0.0.1/a.png", None);
        assert_eq!((odd["details"].as_str().unwrap().chars().count(), odd.get("state"), odd.get("assets"), odd["timestamps"].get("end")), (2, None, None, None));
        assert_eq!(song(&"ü".repeat(300), "a b", "", None)["details"].as_str().unwrap().chars().count(), 128);
    }
}
