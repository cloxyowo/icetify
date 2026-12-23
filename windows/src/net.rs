//! Search, playlist import, lyrics and stream links. Everything here blocks and runs on its own thread.
use crate::store::{Playlist, Track, Tracks};
use regex_lite::Regex;
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, io::{Read, Write}, net::{TcpListener, TcpStream}, os::windows::process::CommandExt,
    path::PathBuf, process::Command, sync::{Arc, Condvar, LazyLock, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

pub const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";
type Res<T> = Result<T, String>;

static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| agent(Some(15)));
static STREAMS: LazyLock<ureq::Agent> = LazyLock::new(|| agent(None));

fn agent(seconds: Option<u64>) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(seconds.map(Duration::from_secs)).timeout_connect(Some(Duration::from_secs(15)))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .max_idle_connections_per_host(8).user_agent(AGENT).build().new_agent()
}

pub fn bytes(url: &str) -> Res<Vec<u8>> {
    HTTP.get(url).call().and_then(|r| r.into_body().with_config().limit(32 << 20).read_to_vec()).map_err(|e| e.to_string())
}
fn text(url: &str, agent: &str) -> Res<String> {
    HTTP.get(url).header("User-Agent", agent).call()
        .and_then(|r| r.into_body().with_config().limit(32 << 20).read_to_string()).map_err(|e| e.to_string())
}
fn str(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Searches the Songs section of YouTube Music.
pub fn search(query: &str) -> Res<Tracks> {
    music("search", json!({ "query": query, "params": "EgWKAQIIAWoMEA4QChADEAQQCRAF" }))
}
/// YouTube Music's own lists for the genres on the Browse page: the US charts, dance, hip-hop, pop and lo-fi.
pub fn chart(genre: usize) -> Res<Tracks> {
    let list = ["PL4fGSI1pDJn6O1LS0XSdF3RyO0Rq_LDeI", "RDCLAK5uy_kHuLGBRAcZKzBFZVa_JWqHcLC-zk1FAeU", "RDCLAK5uy_kw2wIlEv9llILhO0qoMTLsBBhmjzuibAc",
        "RDCLAK5uy_lvsJjhLzHoBcMJgsjxa-_5_uBys41yJ74", "RDCLAK5uy_nZJzoZEBYRptA2XXskbxGTvKkevapT_F4"][genre];
    music("browse", json!({ "browseId": format!("VL{list}") })).and_then(|t| if t.is_empty() { Err("Empty list".into()) } else { Ok(t) })
}
/// Songs that go well with this one, the way YouTube Music picks them for its radio.
pub fn radio(track: &Track) -> Res<Tracks> {
    #[cfg(feature = "driver")]
    if let Some(n) = std::env::var("ICETIFY_RADIO").ok().and_then(|n| n.parse::<usize>().ok()) {
        std::thread::sleep(Duration::from_millis(1000));
        return (0..n).map(|i| Ok(Arc::new(Track { id: format!("Radio{i:06}"), title: format!("Radio {i}"), artist: track.artist.clone(), ..Default::default() }))).collect()
    }
    // Only songs from YouTube Music have a radio worth hearing. Videos and Spotify songs are looked up there first.
    let seed = if is_video(&track.id) && track.art.contains("googleusercontent.com") { track.id.clone() }
        else { search(&format!("{} {}", track.title, track.artist))?.first().ok_or("Song not found")?.id.clone() };
    let others = |mut found: Tracks| { found.retain(|t| t.id != seed && t.id != track.id); found };
    let found = music("next", json!({ "videoId": seed, "playlistId": format!("RDAMVM{seed}"), "isAudioOnly": true })).map(others).unwrap_or_default();
    // YouTube refuses radios on some connections, a VPN for example. What it finds for the artist is the next best thing.
    if found.is_empty() { search(&track.artist).map(others) } else { Ok(found) }
}
fn is_video(id: &str) -> bool { id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') }

fn music(path: &str, mut body: Value) -> Res<Tracks> {
    body["context"] = json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20260101.01.00", "hl": "en" } });
    let body = body.to_string();
    let reply = HTTP.post(format!("https://music.youtube.com/youtubei/v1/{path}?prettyPrint=false"))
        .header("Content-Type", "application/json").header("Origin", "https://music.youtube.com").send(&body)
        .and_then(|r| r.into_body().with_config().limit(32 << 20).read_to_vec()).map_err(|e| e.to_string())?;
    let mut found: Tracks = vec![];
    walk(&serde_json::from_slice(&reply).map_err(|e| e.to_string())?, &mut found);
    Ok(found)
}
fn walk(node: &Value, found: &mut Tracks) {
    match node {
        Value::Array(list) => list.iter().for_each(|n| walk(n, found)),
        Value::Object(map) => {
            // A song that also has a video comes as a pair, the first one is the song
            if let Some(pair) = map.get("playlistPanelVideoWrapperRenderer") { return walk(&pair["primaryRenderer"], found) }
            if let Some(row) = map.get("playlistPanelVideoRenderer") {
                let words = |v: &Value| v["runs"].as_array().map(|runs| runs.iter().map(|r| r["text"].as_str().unwrap_or("")).collect::<String>()).unwrap_or_default();
                let (id, title) = (str(&row["videoId"]), words(&row["title"]));
                if id.is_empty() || title.is_empty() || found.iter().any(|t| t.id == id) { return }
                let art = row["thumbnail"]["thumbnails"].as_array().and_then(|a| a.last()).map(|a| str(&a["url"])).unwrap_or_default();
                found.push(Arc::new(Track { id, title, artist: words(&row["longBylineText"]).split(" • ").next().unwrap_or("").to_string(),
                    art: sized(&art, 544), explicit: row["badges"].to_string().contains("MUSIC_EXPLICIT_BADGE") }));
                return
            }
            let Some(row) = map.get("musicResponsiveListItemRenderer") else { return map.values().for_each(|n| walk(n, found)) };
            let column = |i: usize| row["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array()
                .map(|runs| runs.iter().map(|r| r["text"].as_str().unwrap_or("")).collect::<String>()).unwrap_or_default();
            let (id, title) = (str(&row["playlistItemData"]["videoId"]), column(0));
            if id.is_empty() || title.is_empty() || found.iter().any(|t| t.id == id) { return }
            let art = row["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"].as_array()
                .and_then(|a| a.last()).map(|a| str(&a["url"])).unwrap_or_default();
            found.push(Arc::new(Track { id, title, artist: column(1).split(" • ").next().unwrap_or("").to_string(),
                art: sized(&art, 544), explicit: row.to_string().contains("MUSIC_EXPLICIT_BADGE") }));
        }
        _ => {}
    }
}

/// Google serves its covers in any size.
fn sized(url: &str, px: u32) -> String {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"=w\d+-h\d+").unwrap());
    SIZE.replace(url, format!("=w{px}-h{px}").as_str()).into_owned()
}
/// Rows get by with a small picture.
pub fn thumb(url: &str) -> String {
    let url = sized(url, 120);
    if url.contains("i.ytimg.com/vi/") { url.replace("/hqdefault", "/mqdefault") } else { url }
}

// ---- yt-dlp ----

/// yt-dlp goes out of date quickly, so it runs from a writable copy that can update itself
fn tools() -> (PathBuf, PathBuf) {
    static TOOLS: LazyLock<(PathBuf, PathBuf)> = LazyLock::new(|| {
        let bundled = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("bin"))).unwrap_or_default();
        let dir = crate::store::folder().join("bin");
        let _ = std::fs::create_dir_all(&dir);
        let (tool, marker) = (dir.join("yt-dlp.exe"), dir.join("version"));
        let version = concat!("rust ", env!("CARGO_PKG_VERSION"));
        if (!tool.exists() || std::fs::read_to_string(&marker).unwrap_or_default() != version)
            && std::fs::copy(bundled.join("yt-dlp.exe"), &tool).is_ok() { let _ = std::fs::write(marker, version); }
        (tool, bundled.join("deno.exe"))
    });
    TOOLS.clone()
}
const NO_WINDOW: u32 = 0x0800_0000;
#[cfg(not(feature = "driver"))]
pub fn update_tools() { let _ = Command::new(tools().0).arg("-U").creation_flags(NO_WINDOW).output(); }

// ---- New versions ----

/// The repository by its number, which stays the same when it or its owner gets another name.
#[cfg(not(feature = "driver"))]
const LATEST: &str = "https://api.github.com/repositories/1507950844/releases/latest";
/// The newest release and its page, if it is newer than this program.
pub fn newer() -> Option<(String, String)> {
    #[cfg(feature = "driver")] let reply = std::env::var("ICETIFY_LATEST").ok()?;
    #[cfg(not(feature = "driver"))] let reply = text(LATEST, "Icetify").ok()?;
    let v: Value = serde_json::from_str(&reply).ok()?;
    let (version, page) = (v["tag_name"].as_str()?.trim_start_matches('v').to_string(), str(&v["html_url"]));
    (page.starts_with("https://github.com/") && is_newer(&version, env!("CARGO_PKG_VERSION"))).then_some((version, page))
}
fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u32>> { v.split('.').map(|p| p.parse().ok()).collect() };
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a > b)
}
pub fn open_page(url: &str) {
    #[cfg(feature = "driver")] println!("opens {url}");
    #[cfg(not(feature = "driver"))] let _ = Command::new("explorer").arg(url).spawn();
}

// ---- Loudness ----

/// How much louder than usual songs are, in decibels, as YouTube measured it.
static LOUD: LazyLock<Mutex<HashMap<String, f64>>> = LazyLock::new(Default::default);
fn loudness(page: &str) -> Option<f64> {
    static LOUDNESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""loudnessDb":\s*(-?\d+(?:\.\d+)?)"#).unwrap());
    LOUDNESS.captures(page)?[1].parse().ok()
}
/// What the volume of a song is multiplied with, so loud songs are no louder than the others.
pub fn gain(id: &str) -> f64 { 10f64.powf(-LOUD.lock().unwrap().get(id).map_or(0.0, |db| db.clamp(0.0, 15.0)) / 20.0) }

/// Like `run`, and also remembers how loud the song is. yt-dlp doesn't tell, but the pages it read do.
fn run_song(page: &str, args: &[&str]) -> Res<Value> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("icetify-pages-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if std::fs::create_dir(&dir).is_err() { return run(args) }
    let found = run_in(Some(&dir), &[args, &["--write-pages"]].concat());
    let pages = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "dump"));
    let loud = pages.filter_map(|p| std::fs::read(p).ok()).find_map(|t| loudness(&String::from_utf8_lossy(&t)));
    if let Some(db) = loud { LOUD.lock().unwrap().insert(page.into(), db); }
    let _ = std::fs::remove_dir_all(&dir);
    found
}

fn run(args: &[&str]) -> Res<Value> { run_in(None, args) }
fn run_in(dir: Option<&std::path::Path>, args: &[&str]) -> Res<Value> {
    let (tool, deno) = tools();
    let mut ask = Command::new(tool);
    if let Some(dir) = dir { ask.current_dir(dir); }
    let out = ask.arg("--js-runtimes").arg(format!("deno:{}", deno.display())).arg("--no-warnings")
        .args(["--socket-timeout", "20"]).args(args)
        .env("PYTHONIOENCODING", "utf-8").creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !out.status.success() { return Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// A link that is cut delivers the first megabyte; the one for the rest is on its way.
struct Link { url: String, agent: String, at: Instant, plan: Option<String>, cut: bool }
static LINKS: LazyLock<Mutex<HashMap<String, Link>>> = LazyLock::new(Default::default);

/// Songs that are being looked up right now, so one that is wanted while it is prepared is not looked up twice.
static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static ANSWERED: Condvar = Condvar::new();
struct Turn(String);
impl Turn {
    fn wait(id: &str) -> Turn {
        let mut asked = ANSWERED.wait_while(ASKED.lock().unwrap(), |a| a.as_ref().is_some_and(|a| a.contains(id))).unwrap();
        asked.get_or_insert_default().insert(id.into());
        Turn(id.into())
    }
}
impl Drop for Turn {
    fn drop(&mut self) { if let Some(a) = ASKED.lock().unwrap().as_mut() { a.remove(&self.0); } ANSWERED.notify_all() }
}

/// What yt-dlp knows about a song, its link and the browser name that goes with it.
fn lookup(page: &str, more: &[&str]) -> Res<(Value, String, String)> {
    let info = run_song(page, &[&["-f", "bestaudio[ext=m4a]/bestaudio/best", "--no-playlist", "-J", page], more].concat())?;
    let agent = info["http_headers"]["User-Agent"].as_str().unwrap_or(AGENT).to_string();
    let url = info["url"].as_str().ok_or("No audio")?.to_string();
    Ok((info, url, agent))
}
fn size(info: &Value, url: &str) -> Option<u64> {
    info["filesize"].as_u64().or_else(|| url.split(['?', '&']).find_map(|p| p.strip_prefix("clen="))?.parse().ok())
}
fn works(url: &str, agent: &str, at: u64) -> bool {
    HTTP.get(url).header("User-Agent", agent).header("Range", format!("bytes={at}-{at}")).header("Accept-Encoding", "identity").call().is_ok()
}
/// How long to wait until a link works.
fn pause(info: &Value, now: f64) -> Duration {
    let at = info["available_at"].as_f64().or_else(|| info["requested_downloads"][0]["available_at"].as_f64()).unwrap_or(0.0);
    Duration::from_secs_f64((at - now).clamp(0.0, 12.0))
}

/// Takes twice as long, but its links deliver everything.
fn thorough(page: &str) -> Res<(Value, String, String)> {
    let found = lookup(page, &[])?;
    // The link starts to work a few seconds after it was made
    std::thread::sleep(pause(&found.0, SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64())));
    for _ in 0..4 { if works(&found.1, &found.2, 0) { break } std::thread::sleep(Duration::from_secs(1)) }
    Ok(found)
}
/// Replaces a cut link while its song may already be playing. Without a link for the same file the song has to start over.
fn complete(id: &str, long: Option<u64>, found: Res<(Value, String, String)>) {
    let mut links = LINKS.lock().unwrap();
    let Some(link) = links.get_mut(id).filter(|l| l.cut) else { return };
    match found {
        Ok((info, url, agent)) if long.is_some() && size(&info, &url) == long => { link.url = url; link.agent = agent; link.at = Instant::now(); link.cut = false }
        _ => { links.remove(id); }
    }
}

/// Finds the audio of a song and returns the address of the relay that plays it; one that ends in .mpd describes the pieces of the song.
pub fn stream(track: &Track, fresh: bool) -> Res<String> {
    let _turn = Turn::wait(&track.id);
    let known = LINKS.lock().unwrap().get(&track.id).filter(|l| !fresh && l.at.elapsed().as_secs() < 3600).map(|l| l.plan.is_some());
    if let Some(planned) = known { return Ok(relay(&track.id) + if planned { ".mpd" } else { "" }) }
    #[cfg(feature = "driver")]
    if let Ok(url) = std::env::var("ICETIFY_TONE") {
        std::thread::sleep(Duration::from_millis(std::env::var("ICETIFY_SLOW").ok().and_then(|t| t.parse().ok()).unwrap_or(500)));
        LINKS.lock().unwrap().insert(track.id.clone(), Link { url, agent: AGENT.into(), at: Instant::now(), plan: None, cut: false });
        if let Some(db) = std::env::var("ICETIFY_LOUD").ok().and_then(|t| t.parse().ok()) { LOUD.lock().unwrap().insert(track.id.clone(), db); }
        return Ok(relay(&track.id));
    }
    // Spotify songs have no video id: find them by name
    let video = if is_video(&track.id) { track.id.clone() }
        else { search(&format!("{} {}", track.title, track.artist))?.first().ok_or("Song not found")?.id.clone() };
    let page = format!("https://www.youtube.com/watch?v={video}");
    // The links of YouTube's Vision Pro app need no puzzle and come in half the time, but a third of them stop after the
    // first megabyte. That is a minute of music, enough to fetch another link. A link that didn't play is looked up the thorough way.
    let measured = || { let mut all = LOUD.lock().unwrap(); if let Some(db) = all.get(&page).copied() { all.insert(track.id.clone(), db); } };
    let quick = if fresh { None } else { lookup(&page, &["--extractor-args", "youtube:player_client=visionos"]).ok() };
    measured();
    if let Some((info, url, agent)) = quick {
        if let (Some(plan), Some(long)) = (plan(&url, &agent, &info, &relay(&track.id)), size(&info, &url)) {
            let cut = !works(&url, &agent, long.saturating_sub(1));
            LINKS.lock().unwrap().insert(track.id.clone(), Link { url, agent, at: Instant::now(), plan: Some(plan), cut });
            if cut { let id = track.id.clone(); std::thread::spawn(move || complete(&id, Some(long), thorough(&page))); }
            return Ok(relay(&track.id) + ".mpd")
        }
    }
    let (info, url, agent) = thorough(&page)?;
    measured();
    let plan = plan(&url, &agent, &info, &relay(&track.id));
    let address = relay(&track.id) + if plan.is_some() { ".mpd" } else { "" };
    LINKS.lock().unwrap().insert(track.id.clone(), Link { url, agent, at: Instant::now(), plan, cut: false });
    Ok(address)
}

/// YouTube's songs come in hundreds of pieces. Given only the file, the Windows player reads all of it before the first
/// sound; told where the list of pieces is, it starts at once.
fn plan(url: &str, agent: &str, info: &Value, address: &str) -> Option<String> {
    let codec = info["acodec"].as_str().filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))?;
    let seconds = info["duration"].as_f64().filter(|d| *d > 0.0)?;
    if info["ext"] != "m4a" { return None }
    let head = STREAMS.get(url).header("User-Agent", agent).header("Range", "bytes=0-16383").header("Accept-Encoding", "identity").call().ok()?
        .into_body().with_config().limit(16384).read_to_vec().ok()?;
    let (start, end) = index(&head)?;
    let rate = (info["tbr"].as_f64().unwrap_or(128.0) * 1000.0) as u64;
    Some(format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" mediaPresentationDuration=\"PT{seconds}S\" minBufferTime=\"PT2S\" \
        profiles=\"urn:mpeg:dash:profile:isoff-on-demand:2011\"><Period><AdaptationSet contentType=\"audio\" mimeType=\"audio/mp4\" subsegmentAlignment=\"true\" subsegmentStartsWithSAP=\"1\">\
        <Representation id=\"1\" codecs=\"{codec}\" bandwidth=\"{rate}\"><BaseURL>{address}</BaseURL><SegmentBase indexRange=\"{start}-{}\"><Initialization range=\"0-{}\"/></SegmentBase>\
        </Representation></AdaptationSet></Period></MPD>", end - 1, start - 1))
}
/// Where the list of pieces (sidx) starts and ends in an MP4 file.
fn index(head: &[u8]) -> Option<(usize, usize)> {
    let mut at = 0;
    loop {
        let long = u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?) as usize;
        if long < 8 { return None }
        match head.get(at + 4..at + 8)? { b"sidx" if at > 0 => return Some((at, at + long)), b"moof" | b"mdat" => return None, _ => at += long }
    }
}

/// YouTube wants the browser name that asked for the link, which the Windows player cannot send.
/// This relay on the own computer adds it; the address holds a secret so other programs cannot use it.
fn relay(id: &str) -> String {
    static BASE: LazyLock<(String, u16)> = LazyLock::new(|| {
        use std::hash::{BuildHasher, Hasher};
        let secret = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        let key = format!("{:016x}{:016x}", secret(), secret());
        let door = TcpListener::bind(("127.0.0.1", 0)).expect("no local port");
        let port = door.local_addr().map(|a| a.port()).unwrap_or(0);
        let path = key.clone();
        std::thread::spawn(move || for guest in door.incoming().flatten() {
            let path = path.clone();
            std::thread::spawn(move || { let _ = serve(guest, &path); });
        });
        (key, port)
    });
    format!("http://127.0.0.1:{}/{}/{}", BASE.1, BASE.0, encode(id))
}
fn serve(mut guest: TcpStream, key: &str) -> std::io::Result<()> {
    guest.set_read_timeout(Some(Duration::from_secs(10)))?;
    let (mut head, mut byte) = (Vec::new(), [0u8]);
    while !head.ends_with(b"\r\n\r\n") && head.len() < 16384 {
        if guest.read(&mut byte)? == 0 { return Ok(()) }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head);
    let mut first = head.split(' ');
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let id = path.strip_prefix(&format!("/{key}/"));
    if let Some(id) = id.and_then(|id| id.strip_suffix(".mpd")) {
        let plan = LINKS.lock().unwrap().iter().find(|(k, _)| encode(k) == id).and_then(|(_, l)| l.plan.clone()).unwrap_or_default();
        return write!(guest, "HTTP/1.1 200 OK\r\nContent-Type: application/dash+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{plan}", plan.len())
    }
    let range = head.lines().find(|l| l.to_ascii_lowercase().starts_with("range:")).map_or("bytes=0-", |l| l[6..].trim());
    let until = Instant::now() + Duration::from_secs(40);
    let reply = loop {
        let link = id.and_then(|id| LINKS.lock().unwrap().iter().find(|(k, _)| encode(k) == id).map(|(_, l)| (l.url.clone(), l.agent.clone(), l.cut)));
        let Some((url, agent, cut)) = link else { return guest.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n") };
        match STREAMS.get(&url).header("User-Agent", &agent).header("Range", range).header("Accept-Encoding", "identity").call() {
            Ok(reply) => break reply,
            // Past the end of a cut link: the other one is about to arrive
            Err(ureq::Error::StatusCode(403)) if cut && Instant::now() < until => std::thread::sleep(Duration::from_millis(300)),
            Err(ureq::Error::StatusCode(code)) => return write!(guest, "HTTP/1.1 {code} Failed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            Err(_) => return guest.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        }
    };
    let mut out = format!("HTTP/1.1 {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
        if reply.status().as_u16() == 206 { "206 Partial Content" } else { "200 OK" });
    for name in ["content-type", "content-length", "content-range"] {
        if let Some(v) = reply.headers().get(name).and_then(|v| v.to_str().ok()) { out += &format!("{name}: {v}\r\n") }
    }
    guest.write_all((out + "\r\n").as_bytes())?;
    if method == "HEAD" { return Ok(()) }
    std::io::copy(&mut reply.into_body().into_reader(), &mut guest).map(|_| ())
}

// ---- Import ----

fn with_covers(tracks: Vec<Track>) -> Tracks {
    let mut out = vec![];
    for part in tracks.chunks(8) {
        let jobs: Vec<_> = part.iter().cloned().map(|mut t| std::thread::spawn(move || {
            if let (true, Some(id)) = (t.art.is_empty(), t.id.strip_prefix("spotify:track:")) {
                let url = format!("https://open.spotify.com/oembed?url=https://open.spotify.com/track/{id}");
                if let Some(v) = text(&url, AGENT).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) { t.art = str(&v["thumbnail_url"]) }
            }
            Arc::new(t)
        })).collect();
        out.extend(jobs.into_iter().filter_map(|j| j.join().ok()));
    }
    out
}

pub fn import(link: &str) -> Res<Playlist> {
    let spotify = Regex::new(r"(?:open\.spotify\.com/(?:intl-[\w-]+/)?(?:embed/)?|spotify:)(playlist|album)[/:]([A-Za-z0-9]+)").unwrap();
    let youtube = Regex::new(r"(?:youtube\.com|youtu\.be)/\S*[?&]list=([A-Za-z0-9_-]+)").unwrap();
    let mut list = if let Some(m) = spotify.captures(link) {
        let html = text(&format!("https://open.spotify.com/embed/{}/{}", &m[1], &m[2]), AGENT)?;
        let json = html.split_once("<script id=\"__NEXT_DATA__\"").and_then(|(_, r)| r.split_once('>'))
            .and_then(|(_, r)| r.split_once("</script>")).ok_or("Spotify changed its page")?.0;
        let page: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let entity = &page["props"]["pageProps"]["state"]["data"]["entity"];
        let tracks = entity["trackList"].as_array().ok_or("Spotify changed its page")?.iter().map(|t| Track {
            id: str(&t["uri"]), title: str(&t["title"]), artist: str(&t["subtitle"]).replace('\u{a0}', " "),
            art: String::new(), explicit: t["isExplicit"].as_bool().unwrap_or(false) }).collect();
        let name = str(&entity["name"]);
        Playlist { name: if name.is_empty() { "Spotify playlist".into() } else { name },
            art: str(&entity["coverArt"]["sources"][0]["url"]), tracks: with_covers(tracks) }
    } else if let Some(m) = youtube.captures(link) {
        let list = run(&["--flat-playlist", "--playlist-end", "500", "-J", &format!("https://www.youtube.com/playlist?list={}", &m[1])])?;
        let tracks = list["entries"].as_array().map(|e| e.iter().filter(|e| e["id"].is_string()
            && !matches!(e["title"].as_str(), Some("[Private video]" | "[Deleted video]"))).map(|e| {
            let by = if e["uploader"].is_string() { str(&e["uploader"]) } else { str(&e["channel"]) };
            Arc::new(Track { id: str(&e["id"]), title: str(&e["title"]), artist: by.trim_end_matches(" - Topic").to_string(),
                art: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", str(&e["id"])), explicit: false })
        }).collect()).unwrap_or_default();
        let name = str(&list["title"]);
        Playlist { name: if name.is_empty() { "YouTube playlist".into() } else { name },
            art: list["thumbnails"].as_array().and_then(|a| a.last()).map(|t| str(&t["url"])).unwrap_or_default(), tracks }
    } else { return Err("Paste a Spotify or YouTube playlist link".into()) };
    if list.tracks.is_empty() { return Err("No songs found".into()) }
    let mut seen = std::collections::HashSet::new();
    list.tracks.retain(|t| seen.insert(t.id.clone()));
    Ok(list)
}

// ---- Lyrics ----

/// The time is -1 for lyrics without timestamps.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub time: f64, pub text: String }

pub fn parse(lrc: &str) -> Vec<Line> {
    let stamp = Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\](.*)").unwrap();
    lrc.lines().filter_map(|row| stamp.captures(row)).map(|m| Line {
        time: m[1].parse::<f64>().unwrap_or(0.0) * 60.0 + m[2].parse::<f64>().unwrap_or(0.0), text: m[3].trim().to_string() }).collect()
}

/// Looks up LRCLIB, preferring synced lyrics whose length matches this recording.
pub fn lyrics(track: &Track, seconds: f64) -> Res<Vec<Line>> {
    let cut = Regex::new(r"\s*[(\[].*?[)\]]").unwrap().replace_all(&track.title, "").into_owned();
    let title = if cut.is_empty() { track.title.clone() } else { cut };
    let artist = track.artist.trim_end_matches(" - Topic");
    let ask = |query: String| -> Res<Vec<Value>> {
        let t = text(&format!("https://lrclib.net/api/search?{query}"), "Icetify (https://github.com/cloxyowo/icetify)")?;
        serde_json::from_str(&t).map_err(|e| e.to_string())
    };
    let mut found = ask(format!("track_name={}&artist_name={}", encode(&title), encode(artist)))?;
    if found.is_empty() { found = ask(format!("q={}", encode(&format!("{artist} {title}"))))? }
    let gap = |x: &Value| if seconds > 0.0 { (x["duration"].as_f64().unwrap_or(0.0) - seconds).abs() } else { 0.0 };
    let has = |x: &&Value, name: &str| x[name].as_str().is_some_and(|s| !s.is_empty());
    let best = found.iter().filter(|x| has(x, "syncedLyrics") && gap(x) <= 8.0).min_by(|a, b| gap(a).total_cmp(&gap(b)));
    if let Some(x) = best { return Ok(parse(x["syncedLyrics"].as_str().unwrap_or(""))) }
    Ok(found.iter().find(|x| has(x, "plainLyrics")).map(|x| x["plainLyrics"].as_str().unwrap_or("").split('\n')
        .map(|l| Line { time: -1.0, text: l.to_string() }).collect()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_is_found() {
        let part = |kind: &[u8], long: u32| { let mut v = long.to_be_bytes().to_vec(); v.extend(kind); v.resize(long as usize, 0); v };
        let file = [part(b"ftyp", 24), part(b"moov", 735), part(b"sidx", 440), part(b"moof", 90)].concat();
        assert_eq!(super::index(&file), Some((759, 1199)));
        assert_eq!(super::index(&[part(b"ftyp", 24), part(b"moov", 735), part(b"mdat", 99)].concat()), None);
        assert_eq!(super::index(&[0; 40]), None);
        assert_eq!(super::index(b"RIFF"), None);
    }
    /// The song plays from a cut link, and what lies behind the cut arrives once the other link is there.
    #[test]
    fn cut_links_are_completed() {
        let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || for mut guest in door.incoming().flatten() {
            let (mut head, mut byte) = (Vec::new(), [0u8]);
            while !head.ends_with(b"\r\n\r\n") && guest.read(&mut byte).unwrap_or(0) > 0 { head.push(byte[0]) }
            let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
            let at: u64 = head.split("bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).unwrap_or(0);
            let bad = at > 1_000_000 && head.contains("/cut");
            let _ = guest.write_all(if bad { b"HTTP/1.1 403 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice() } else { b"HTTP/1.1 206 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx" });
        });
        let (cut, all) = (format!("{base}/cut"), format!("{base}/all"));
        assert_eq!([(&cut, 0), (&cut, 2_000_000), (&all, 2_000_000)].map(|(url, at)| works(url, AGENT, at)), [true, false, true]);
        let put = |id: &str| LINKS.lock().unwrap().insert(id.into(), Link { url: cut.clone(), agent: AGENT.into(), at: Instant::now(), plan: None, cut: true });
        put("one"); put("two");
        assert!(works(&relay("one"), AGENT, 0));
        let ask = |id: &str| { let url = relay(id); std::thread::spawn(move || works(&url, AGENT, 2_000_000)) };
        let (one, two) = (ask("one"), ask("two"));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!one.is_finished() && !two.is_finished());
        let found = |long: u64| Ok((json!({ "filesize": long }), all.clone(), AGENT.to_string()));
        complete("one", Some(3_000_000), found(3_000_000));
        complete("two", Some(3_000_000), found(9)); // another file
        assert_eq!((one.join().unwrap(), two.join().unwrap()), (true, false));
    }
    #[test]
    fn links_that_need_time_get_it() {
        assert_eq!(size(&json!({}), "https://a/b?x=1&clen=123&y=2"), Some(123));
        assert_eq!([json!({ "available_at": 103.5 }), json!({ "available_at": 90 }), json!({ "available_at": 9999 }), json!({ "requested_downloads": [{ "available_at": 102 }] }), json!({})]
            .map(|i| pause(&i, 100.0).as_secs_f64()), [3.5, 0.0, 12.0, 2.0, 0.0]);
    }
    #[test]
    fn radio_songs_are_read() {
        let row = |id: &str, badge: bool| json!({ "playlistPanelVideoRenderer": { "videoId": id, "title": { "runs": [{ "text": "Song" }, { "text": " two" }] },
            "longBylineText": { "runs": [{ "text": "Someone" }, { "text": " & " }, { "text": "Other" }, { "text": " • " }, { "text": "Album" }] },
            "thumbnail": { "thumbnails": [{ "url": "https://lh3.googleusercontent.com/a=w60-h60" }, { "url": "https://lh3.googleusercontent.com/a=w226-h226-l90-rj" }] },
            "badges": if badge { json!([{ "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } }]) } else { Value::Null } } });
        let mut found = vec![];
        walk(&json!({ "contents": [row("a", true), { "playlistPanelVideoWrapperRenderer": { "primaryRenderer": row("b", false), "counterpart": [row("video", false)] } }, row("a", false)] }), &mut found);
        assert_eq!(found.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!((found[0].title.as_str(), found[0].artist.as_str(), found[0].explicit, found[1].explicit), ("Song two", "Someone & Other", true, false));
        assert_eq!(found[0].art, "https://lh3.googleusercontent.com/a=w544-h544-l90-rj");
    }
    #[test]
    fn versions_are_compared() {
        assert!(is_newer("0.16.0", "0.15.0") && is_newer("0.10.0", "0.9.9") && is_newer("1.0", "0.15.0"));
        assert!(!is_newer("0.15.0", "0.15.0") && !is_newer("0.9.0", "0.15.0") && !is_newer("beta", "0.15.0") && !is_newer("", "0.15.0"));
    }
    #[test]
    fn loud_songs_get_quieter() {
        assert_eq!((loudness(r#"{"audioConfig":{"loudnessDb":2.12,"perceptualLoudnessDb":-11.88}}"#), loudness(r#""loudnessDb": -7"#), loudness("nothing")), (Some(2.12), Some(-7.0), None));
        for (id, db) in [("loud", 6.0206), ("quiet", -9.0), ("odd", 99.0)] { LOUD.lock().unwrap().insert(id.into(), db); }
        assert!((gain("loud") - 0.5).abs() < 1e-4 && gain("quiet") == 1.0 && gain("odd") > 0.17 && gain("unknown") == 1.0);
    }
    #[test]
    fn lrc() {
        let l = parse("[ar:x]\n[00:01.50] Hello there\n[01:02]\nnope");
        assert_eq!(l, vec![Line { time: 1.5, text: "Hello there".into() }, Line { time: 62.0, text: "".into() }]);
    }
    #[test]
    fn covers_get_small() {
        assert_eq!(thumb("https://lh3.googleusercontent.com/a=w544-h544-l90-rj"), "https://lh3.googleusercontent.com/a=w120-h120-l90-rj");
        assert_eq!(thumb("https://i.ytimg.com/vi/abc/hqdefault.jpg"), "https://i.ytimg.com/vi/abc/mqdefault.jpg");
        assert_eq!(thumb(""), "");
    }
    #[test]
    fn bad_links_are_refused() { assert!(import("https://example.com/list").is_err()); }
    #[test]
    fn encoding() { assert_eq!(encode("a b&ü"), "a%20b%26%C3%BC"); }
}
#[cfg(test)]
mod online {
    /// Needs the internet: cargo test -- --ignored
    #[test] #[ignore]
    fn radio() {
        let list = super::search("Bohemian Rhapsody Queen").unwrap();
        let songs = super::radio(&list[0]).unwrap();
        println!("{} {:?}", songs.len(), songs.iter().take(8).map(|t| format!("{} - {} {}", t.artist, t.title, t.art)).collect::<Vec<_>>());
        assert!(songs.len() > 5);
    }
    #[test] #[ignore]
    fn spotify() { let p = super::import("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"); println!("{:?}", p.map(|p| (p.name, p.art, p.tracks.len(), p.tracks[0].clone()))); }
}
