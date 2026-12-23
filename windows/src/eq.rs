//! The equalizer: ten bands and a limiter, hooked into the Windows player as an audio effect.
use std::{f64::consts::PI, sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed}};

pub const LOUD: f64 = 12.0;
pub type Bands = [f64; 10];
pub const HERTZ: [f64; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const NAMES: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
pub const PRESETS: [(&str, Bands); 11] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [7.0, 6.0, 5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 6.0, 7.0]),
    ("Vocals", [-3.0, -2.0, -1.0, 1.0, 3.0, 4.0, 4.0, 3.0, 1.0, 0.0]),
    ("Jazz", [3.0, 2.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Rock", [5.0, 4.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 4.0]),
    ("Pop", [-1.0, 0.0, 2.0, 3.0, 4.0, 3.0, 1.0, 0.0, 1.0, 1.0]),
    ("Hip-hop", [6.0, 5.0, 3.0, 2.0, -1.0, -1.0, 1.0, 0.0, 2.0, 3.0]),
    ("Electronic", [5.0, 4.0, 2.0, 0.0, -2.0, 1.0, 0.0, 2.0, 4.0, 5.0]),
    ("Acoustic", [4.0, 3.0, 2.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 1.0]),
    ("Classical", [4.0, 3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0]),
];

static ON: AtomicBool = AtomicBool::new(false);
static WANTED: [AtomicI32; 10] = [const { AtomicI32::new(0) }; 10];
/// The equalizer as it is saved. `own` keeps what someone set by hand while they try the presets.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Sound { pub on: bool, pub bands: Bands, pub own: Bands }
impl Sound {
    pub fn read(v: &serde_json::Value) -> Sound {
        let bands = |v: &serde_json::Value| std::array::from_fn(|i| v[i].as_f64().unwrap_or(0.0).clamp(-LOUD, LOUD));
        Sound { on: v["on"].as_bool().unwrap_or(false), bands: bands(&v["bands"]), own: bands(&v["own"]) }
    }
    pub fn preset(&self) -> Option<usize> { PRESETS.iter().position(|p| p.1 == self.bands) }
    pub fn name(&self) -> &'static str { if !self.on { "Off" } else { self.preset().map_or("Custom", |i| PRESETS[i].0) } }
}

/// What the equalizer does from now on, in the middle of a song too.
pub fn set(on: bool, bands: &Bands) {
    for (to, v) in WANTED.iter().zip(bands) { to.store((v * 100.0) as i32, Relaxed) }
    ON.store(on, Relaxed);
}
fn wanted() -> (bool, Bands) {
    let on = ON.load(Relaxed);
    (on, std::array::from_fn(|i| if on { WANTED[i].load(Relaxed) as f64 / 100.0 } else { 0.0 }))
}

const WIDTH: f64 = 1.41; // a band reaches to its neighbours
const STEP: usize = 64;

/// One bell of the curve, after the "Audio EQ Cookbook".
#[derive(Clone, Copy, Default)]
struct Bell { b0: f64, b1: f64, b2: f64, a2: f64 }
impl Bell {
    fn new(hertz: f64, db: f64, rate: f64) -> Bell {
        if db == 0.0 || hertz >= rate * 0.49 { return Bell { b0: 1.0, ..Default::default() } }
        let (a, w) = (10f64.powf(db / 40.0), 2.0 * PI * hertz / rate);
        let alpha = w.sin() / (2.0 * WIDTH);
        let a0 = 1.0 + alpha / a;
        Bell { b0: (1.0 + alpha * a) / a0, b1: -2.0 * w.cos() / a0, b2: (1.0 - alpha * a) / a0, a2: (1.0 - alpha / a) / a0 }
    }
    fn loudness(&self, hertz: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * hertz / rate;
        let size = |a: f64, b: f64, c: f64| (a + b * w.cos() + c * (2.0 * w).cos()).powi(2) + (b * w.sin() + c * (2.0 * w).sin()).powi(2);
        10.0 * (size(self.b0, self.b1, self.b2) / size(1.0, self.b1, self.a2)).log10()
    }
}
/// How much louder the loudest tone gets.
fn peak(bands: &Bands, rate: f64) -> f64 {
    let bells: Vec<Bell> = bands.iter().zip(HERTZ).map(|(db, hz)| Bell::new(hz, *db, rate)).collect();
    (0..80).map(|i| 20.0 * 1000f64.powf(i as f64 / 79.0)).filter(|hz| *hz < rate * 0.49)
        .map(|hz| bells.iter().map(|b| b.loudness(hz, rate)).sum()).fold(0.0, f64::max)
}

pub struct Engine {
    rate: f64, channels: usize, target: Bands, target_pre: f64, now: Bands, pre: f64, bells: [Bell; 10], memory: Vec<[[f64; 2]; 10]>,
    // The limiter hears the music a moment early, so it can turn it down before a peak arrives
    early: Vec<f32>, gains: Vec<f64>, at: usize, sum: f64, still: usize, gain: f64, hold: usize, back: f64,
}
impl Engine {
    pub fn new(rate: u32, channels: usize) -> Engine {
        let (n, channels) = ((rate as usize / 200).max(1), channels.max(1));
        let (_, now) = wanted();
        let mut e = Engine { rate: rate as f64, channels, target: now, target_pre: 0.0, now, pre: 0.0, bells: [Bell::default(); 10], memory: vec![[[0.0; 2]; 10]; channels],
            early: vec![0.0; n * channels], gains: vec![1.0; n], at: 0, sum: n as f64, still: n, gain: 1.0, hold: 0, back: 1.0 - (-1.0 / (0.15 * rate as f64)).exp() };
        e.target_pre = -peak(&now, e.rate) / 2.0;
        e.pre = e.target_pre;
        e.tune();
        e
    }
    /// Forgets the sound so far, after a jump in the song.
    pub fn clear(&mut self) {
        self.memory.fill([[0.0; 2]; 10]); self.early.fill(0.0); self.gains.fill(1.0);
        self.sum = self.gains.len() as f64; self.still = self.gains.len(); self.gain = 1.0; self.hold = 0;
    }
    fn tune(&mut self) { for i in 0..10 { self.bells[i] = Bell::new(HERTZ[i], self.now[i], self.rate) } }
    pub fn run(&mut self, sound: &mut [f32]) {
        let (on, target) = wanted();
        // Half of the boost makes everything else quieter, the limiter takes care of the rest
        if target != self.target { self.target = target; self.target_pre = -peak(&target, self.rate) / 2.0 }
        for part in sound.chunks_mut(STEP * self.channels) { self.part(part, on) }
    }
    fn part(&mut self, sound: &mut [f32], on: bool) {
        // Glides to new settings, a sudden change would click
        if self.now != self.target || self.pre != self.target_pre {
            let near = |now: f64, to: f64| if (to - now).abs() < 0.02 { to } else { now + (to - now) * 0.06 };
            for i in 0..10 { self.now[i] = near(self.now[i], self.target[i]) }
            self.pre = near(self.pre, self.target_pre);
            self.tune();
        }
        for i in 0..10 {
            let b = self.bells[i];
            if self.now[i] == 0.0 { for m in &mut self.memory { m[i] = [0.0; 2] } continue }
            for (ch, m) in self.memory.iter_mut().enumerate() {
                let [mut p, mut q] = m[i];
                for v in sound.iter_mut().skip(ch).step_by(self.channels) {
                    let x = *v as f64;
                    let y = b.b0 * x + p;
                    p = b.b1 * (x - y) + q;
                    q = b.b2 * x - b.a2 * y;
                    *v = y as f32;
                }
                let calm = |v: f64| if v.abs() < 1e-15 || !v.is_finite() { 0.0 } else { v };
                m[i] = [calm(p), calm(q)];
            }
        }
        if self.pre != 0.0 { let k = 10f64.powf(self.pre / 20.0) as f32; for v in sound.iter_mut() { *v *= k } }
        let n = self.gains.len();
        for frame in sound.chunks_exact_mut(self.channels) {
            let top = if on { frame.iter().fold(0f32, |a, v| a.max(v.abs())) as f64 } else { 0.0 };
            if top > 1.0 { self.gain = self.gain.min(1.0 / top); self.hold = n }
            else if self.hold > 0 { self.hold -= 1 }
            else if self.gain < 1.0 { self.gain += (1.0 - self.gain) * self.back; if self.gain > 0.9999 { self.gain = 1.0 } }
            self.sum += self.gain - self.gains[self.at];
            self.gains[self.at] = self.gain;
            self.still = if self.gain == 1.0 { self.still + 1 } else { 0 };
            if self.still >= n { self.sum = n as f64 }
            let k = (self.sum / n as f64) as f32;
            let old = &mut self.early[self.at * self.channels..][..self.channels];
            for (v, e) in frame.iter_mut().zip(old) { let out = *e * k; *e = *v; *v = out }
            self.at = (self.at + 1) % n;
        }
    }
}

/// The part Windows talks to. The program's manifest tells it where to find "Icetify.Equalizer".
pub mod effect {
    use super::*;
    use std::sync::Mutex;
    use windows::{core::{implement, IInspectable, Interface, OutRef, Ref, Result, HRESULT, HSTRING}, Foundation::Collections::{IPropertySet, IVectorView},
        Media::{AudioBufferAccessMode, IMediaExtension, IMediaExtension_Impl, MediaProperties::AudioEncodingProperties,
            Effects::{IBasicAudioEffect, IBasicAudioEffect_Impl, MediaEffectClosedReason, ProcessAudioFrameContext}},
        Win32::System::WinRT::{IActivationFactory, IActivationFactory_Impl, IMemoryBufferByteAccess}};

    pub const NAME: &str = "Icetify.Equalizer";
    /// Older versions of Windows (before 10 1903) don't find the effect, and a player that was given it would stay silent.
    pub fn works() -> bool {
        static WORKS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *WORKS.get_or_init(|| unsafe { windows::Win32::System::WinRT::RoGetActivationFactory::<IActivationFactory>(&HSTRING::from(NAME)) }.is_ok())
    }
    /// For tests: samples heard, and how loud they were before and after.
    #[cfg(feature = "driver")]
    pub static METER: Mutex<(u64, f64, f64)> = Mutex::new((0, 0.0, 0.0));

    #[implement(IBasicAudioEffect, IMediaExtension)]
    struct Effect(Mutex<Option<Engine>>);
    impl IMediaExtension_Impl for Effect_Impl { fn SetProperties(&self, _: Ref<IPropertySet>) -> Result<()> { Ok(()) } }
    impl IBasicAudioEffect_Impl for Effect_Impl {
        fn UseInputFrameForOutput(&self) -> Result<bool> { Ok(true) }
        fn SupportedEncodingProperties(&self) -> Result<IVectorView<AudioEncodingProperties>> {
            let mut all = vec![];
            for rate in [44100, 48000, 96000] { for channels in [2, 1] {
                let p = AudioEncodingProperties::CreatePcm(rate, channels, 32)?;
                p.SetSubtype(&HSTRING::from("Float"))?;
                all.push(Some(p));
            } }
            Ok(all.into())
        }
        fn SetEncodingProperties(&self, p: Ref<AudioEncodingProperties>) -> Result<()> {
            let p = p.ok()?;
            *self.0.lock().unwrap() = Some(Engine::new(p.SampleRate()?, p.ChannelCount()? as usize));
            Ok(())
        }
        fn ProcessFrame(&self, context: Ref<ProcessAudioFrameContext>) -> Result<()> {
            let buffer = context.ok()?.InputFrame()?.LockBuffer(AudioBufferAccessMode::ReadWrite)?;
            let long = buffer.Length()?;
            let memory = buffer.CreateReference()?;
            let (mut start, mut room) = (std::ptr::null_mut(), 0);
            unsafe { memory.cast::<IMemoryBufferByteAccess>()?.GetBuffer(&mut start, &mut room)? };
            if start.is_null() || start as usize % 4 != 0 { return Ok(()) }
            // SAFETY: the buffer is locked and holds 32 bit floats, the only kind this effect accepts
            let sound = unsafe { std::slice::from_raw_parts_mut(start as *mut f32, long.min(room) as usize / 4) };
            #[cfg(feature = "driver")]
            let before = sound.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
            if let Some(e) = self.0.lock().unwrap().as_mut() { e.run(sound) }
            #[cfg(feature = "driver")]
            { let mut m = METER.lock().unwrap(); m.0 += sound.len() as u64; m.1 += before; m.2 += sound.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() }
            Ok(())
        }
        fn Close(&self, _: MediaEffectClosedReason) -> Result<()> { Ok(()) }
        fn DiscardQueuedFrames(&self) -> Result<()> { if let Some(e) = self.0.lock().unwrap().as_mut() { e.clear() } Ok(()) }
    }

    #[implement(IActivationFactory)]
    struct Factory;
    impl IActivationFactory_Impl for Factory_Impl {
        fn ActivateInstance(&self) -> Result<IInspectable> { Ok(IBasicAudioEffect::from(Effect(Mutex::new(None))).cast()?) }
    }
    /// Windows looks for this name when it needs the effect.
    #[no_mangle]
    extern "system" fn DllGetActivationFactory(name: Ref<HSTRING>, factory: OutRef<IActivationFactory>) -> HRESULT {
        if *name != NAME { return HRESULT(0x80040111u32 as i32) } // class not available
        factory.write(Some(Factory.into())).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hertz: f64, rate: u32, loud: f64, frames: usize) -> Vec<f32> {
        (0..frames * 2).map(|i| (loud * (2.0 * PI * hertz * (i / 2) as f64 / rate as f64).sin()) as f32).collect()
    }
    /// How many decibels louder the second half of a tone comes out.
    fn change(e: &mut Engine, hertz: f64, rate: u32) -> f64 {
        let input = tone(hertz, rate, 0.1, rate as usize);
        let mut out = input.clone();
        for part in out.chunks_mut(882) { e.run(part) }
        let sum = |v: &[f32]| v[v.len() / 2..].iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        10.0 * (sum(&out) / sum(&input)).log10()
    }
    // One test, because the settings are the same for the whole program
    #[test]
    fn it_does_what_the_sliders_say() {
        for rate in [44100u32, 48000] {
            // Off: the same samples, five milliseconds later
            set(false, &PRESETS[1].1);
            let mut e = Engine::new(rate, 2);
            let loud: Vec<f32> = tone(997.0, rate, 1.3, 20000);
            let mut out = loud.clone();
            for part in out.chunks_mut(1000) { e.run(part) }
            let late = rate as usize / 200 * 2;
            assert_eq!(out[late..], loud[..loud.len() - late]);
            // Every band moves its own tone by what its slider says, less what makes room for it
            for n in 0..10 { for db in [-12.0, 6.0] {
                let mut bands = [0.0; 10]; bands[n] = db;
                set(true, &bands);
                let got = change(&mut Engine::new(rate, 2), HERTZ[n], rate);
                assert!((got - (db - db.max(0.0) / 2.0)).abs() < 0.3, "{} Hz {db} dB at {rate}: {got}", HERTZ[n]);
            } }
            // A preset switched on in the middle of a song
            set(false, &[0.0; 10]);
            let mut e = Engine::new(rate, 2);
            assert!(change(&mut e, 62.0, rate).abs() < 0.01);
            set(true, &PRESETS[1].1);
            let (low, high) = (change(&mut e, 62.0, rate), change(&mut e, 4000.0, rate));
            assert!(low - high > 6.0 && low > 2.0, "{low} {high}");
            // Nothing gets louder than full, whatever is set and however loud the song is
            for (_, bands) in PRESETS.iter().chain([&("All", [LOUD; 10])]) {
                set(true, bands);
                let mut e = Engine::new(rate, 2);
                let mut seed = 1u32;
                let mut noise: Vec<f32> = (0..rate as usize).map(|i| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    if i / 9000 % 2 == 0 { 0.0 } else if seed >> 31 == 0 { 1.0 } else { -1.0 } }).collect();
                for part in noise.chunks_mut(960) { e.run(part) }
                assert!(noise.iter().all(|v| v.abs() <= 1.0001), "{}", noise.iter().fold(0f32, |a, v| a.max(v.abs())));
            }
        }
        set(true, &PRESETS[1].1);
        let (mut e, mut song) = (Engine::new(48000, 2), tone(200.0, 48000, 0.9, 480000));
        let start = std::time::Instant::now();
        for part in song.chunks_mut(960) { e.run(part) }
        println!("ten seconds of music take {:?}", start.elapsed());
    }
}
