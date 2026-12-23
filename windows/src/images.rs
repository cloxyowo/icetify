//! Loads covers in the background, shrinks them to the size they are shown in and forgets the ones not seen for a while.
use crate::{app::Msg, glass, net};
use skia_safe::{surfaces, Data, FilterMode, Image, ImageInfo, MipmapMode, Paint, Rect, SamplingOptions};
use std::{collections::HashMap, sync::{Arc, Condvar, Mutex}};

/// Skia pictures on the CPU never change, so they may travel between threads.
pub struct Shared(pub Image, pub Option<Image>);
unsafe impl Send for Shared {}

struct Entry { image: Option<Image>, wash: Option<Image>, used: f64, bytes: usize, failed: bool }
type Queue = Arc<(Mutex<Vec<(String, i32)>>, Condvar)>;
pub struct Images { all: HashMap<(String, bool), Entry>, queue: Queue, pub now: f64, total: usize }

const ROOM: usize = 24 << 20;

impl Images {
    pub fn new(send: impl Fn(Msg) + Clone + Send + 'static) -> Images {
        let queue: Queue = Default::default();
        for _ in 0..4 {
            let (queue, send) = (queue.clone(), send.clone());
            std::thread::spawn(move || loop {
                let mut list = queue.0.lock().unwrap();
                // What was asked for last is on screen now
                let (url, px) = loop { if let Some(job) = list.pop() { break job } list = queue.1.wait(list).unwrap() };
                drop(list);
                let big = px > 200;
                let image = load(if big { url.clone() } else { net::thumb(&url) }.as_str(), px).map(|i| { let w = if big { glass::wash(&i) } else { None }; Shared(i, w) });
                send(Msg::Image(url, big, image));
            });
        }
        Images { all: HashMap::new(), queue, now: 0.0, total: 0 }
    }
    pub fn arrived(&mut self, url: String, big: bool, image: Option<Shared>) {
        let Some(e) = self.all.get_mut(&(url, big)) else { return };
        match image {
            Some(Shared(i, w)) => { e.bytes = (i.width() * i.height() * 4) as usize; self.total += e.bytes; e.image = Some(i); e.wash = w }
            None => e.failed = true
        }
        if self.total > ROOM {
            let mut old: Vec<_> = self.all.iter().filter(|(_, e)| e.image.is_some() && self.now - e.used > 3.0).map(|(k, e)| (k.clone(), e.used)).collect();
            old.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (k, _) in old { if self.total <= ROOM * 3 / 4 { break } if let Some(e) = self.all.remove(&k) { self.total -= e.bytes } }
        }
    }
    fn entry(&mut self, url: &str, px: i32) -> Option<&mut Entry> {
        if url.is_empty() { return None }
        let (now, queue) = (self.now, &self.queue);
        let e = self.all.entry((url.to_string(), px > 200)).or_insert_with(|| {
            queue.0.lock().unwrap().push((url.to_string(), px));
            queue.1.notify_one();
            Entry { image: None, wash: None, used: now, bytes: 0, failed: false }
        });
        e.used = now;
        Some(e)
    }
    #[cfg(feature = "driver")] pub fn bytes(&self) -> usize { self.total }
    /// The picture in this many pixels, or nothing while it is loading.
    pub fn get(&mut self, url: &str, px: i32) -> Option<Image> { self.entry(url, px)?.image.clone() }
    /// The large picture with its blurred copy. The bool tells whether loading is over.
    pub fn large(&mut self, url: &str, px: i32) -> (bool, Option<Image>, Option<Image>) {
        match self.entry(url, px.max(201)) { None => (true, None, None), Some(e) => (e.failed || e.image.is_some(), e.image.clone(), e.wash.clone()) }
    }
    /// Covers that failed are tried again, for example when the connection is back.
    pub fn retry(&mut self) { self.all.retain(|_, e| !e.failed) }
}

/// Cut to a square and shrunk, so scrolling never has to decode anything.
fn load(url: &str, px: i32) -> Option<Image> {
    let image = Image::from_encoded(Data::new_copy(&net::bytes(url).ok()?))?;
    let (w, h) = (image.width() as f32, image.height() as f32);
    let side = w.min(h);
    let px = px.min(side as i32).max(1);
    let mut s = surfaces::raster(&ImageInfo::new_n32_premul((px, px), None), None, None)?;
    let part = Rect::from_xywh((w - side) / 2.0, (h - side) / 2.0, side, side);
    s.canvas().draw_image_rect_with_sampling_options(&image, Some((&part, skia_safe::canvas::SrcRectConstraint::Strict)), Rect::from_wh(px as f32, px as f32),
        SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear), &Paint::default());
    Some(s.image_snapshot())
}
