//! Plays audio with the player built into Windows, which also brings the media keys and the volume flyout.
use crate::store::Track;
use windows::{core::{Result, HSTRING}, Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{Core::MediaSource, Streaming::Adaptive::AdaptiveMediaSource, MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControlsButton as Key,
        Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerAudioCategory}}, Storage::Streams::RandomAccessStreamReference};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Playing, Waiting, Ended, Failed, Seeked, PlayKey, PauseKey, NextKey, PreviousKey }

/// Gets a song ready to play; takes a moment, so not on the thread of the window.
pub fn source(url: &str) -> Result<MediaSource> {
    let uri = |url: &str| Uri::CreateUri(&HSTRING::from(url));
    let Some(file) = url.strip_suffix(".mpd") else { return MediaSource::CreateFromUri(&uri(url)?) };
    let pieces = || -> Result<MediaSource> { MediaSource::CreateFromAdaptiveMediaSource(&AdaptiveMediaSource::CreateFromUriAsync(&uri(url)?)?.join()?.MediaSource()?) };
    pieces().or_else(|_| MediaSource::CreateFromUri(&uri(file)?))
}

pub struct Player { media: MediaPlayer }

impl Player {
    pub fn new(send: impl Fn(Event) + Clone + Send + Sync + 'static) -> Result<Player> {
        let media = MediaPlayer::new()?;
        media.SetAudioCategory(MediaPlayerAudioCategory::Media)?;
        media.CommandManager()?.SetIsEnabled(false)?; // the app decides what the media keys do
        if crate::eq::effect::works() { let _ = media.AddAudioEffect(&HSTRING::from(crate::eq::effect::NAME), true, None::<&windows::Foundation::Collections::IPropertySet>); }
        let session = media.PlaybackSession()?;
        let tell = send.clone();
        session.PlaybackStateChanged(&TypedEventHandler::new(move |s: windows::core::Ref<windows::Media::Playback::MediaPlaybackSession>, _| {
            if let Some(s) = s.as_ref() {
                match s.PlaybackState()? {
                    MediaPlaybackState::Playing => tell(Event::Playing),
                    MediaPlaybackState::Buffering | MediaPlaybackState::Opening => tell(Event::Waiting),
                    _ => {}
                }
            }
            Ok(())
        }))?;
        let tell = send.clone();
        session.SeekCompleted(&TypedEventHandler::new(move |_, _| { tell(Event::Seeked); Ok(()) }))?;
        let tell = send.clone();
        media.MediaEnded(&TypedEventHandler::new(move |_, _| { tell(Event::Ended); Ok(()) }))?;
        let tell = send.clone();
        media.MediaFailed(&TypedEventHandler::new(move |_, _| { tell(Event::Failed); Ok(()) }))?;
        let keys = media.SystemMediaTransportControls()?;
        keys.SetIsPlayEnabled(true)?; keys.SetIsPauseEnabled(true)?; keys.SetIsNextEnabled(true)?; keys.SetIsPreviousEnabled(true)?;
        keys.ButtonPressed(&TypedEventHandler::new(move |_, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
            if let Some(e) = e.as_ref() {
                match e.Button()? { Key::Play => send(Event::PlayKey), Key::Pause => send(Event::PauseKey),
                    Key::Next => send(Event::NextKey), Key::Previous => send(Event::PreviousKey), _ => {} }
            }
            Ok(())
        }))?;
        Ok(Player { media })
    }

    pub fn open(&self, source: &MediaSource, at: f64) -> Result<()> {
        self.media.SetSource(source)?;
        if at > 0.0 { self.seek(at) }
        self.media.Play()
    }
    pub fn stop(&self) { let _ = self.media.Pause(); let _ = self.media.SetSource(None); }
    pub fn play(&self) { let _ = self.media.Play(); self.status(true) }
    pub fn pause(&self) { let _ = self.media.Pause(); self.status(false) }
    pub fn seek(&self, at: f64) {
        let _ = self.media.PlaybackSession().and_then(|s| s.SetPosition(TimeSpan { duration: (at.max(0.0) * 1e7) as i64 }));
    }
    pub fn volume(&self, v: f64) { let _ = self.media.SetVolume(v.clamp(0.0, 1.0)); }
    pub fn position(&self) -> f64 { self.media.PlaybackSession().and_then(|s| s.Position()).map_or(0.0, |t| t.duration as f64 / 1e7) }
    pub fn duration(&self) -> f64 { self.media.PlaybackSession().and_then(|s| s.NaturalDuration()).map_or(0.0, |t| t.duration as f64 / 1e7) }

    fn status(&self, playing: bool) {
        let _ = self.media.SystemMediaTransportControls().and_then(|k|
            k.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused }));
    }
    /// What Windows shows in the volume flyout and on the lock screen.
    pub fn describe(&self, t: &Track) -> Result<()> {
        let keys = self.media.SystemMediaTransportControls()?;
        keys.SetIsEnabled(true)?;
        let shown = keys.DisplayUpdater()?;
        shown.ClearAll()?;
        shown.SetType(MediaPlaybackType::Music)?;
        shown.MusicProperties()?.SetTitle(&HSTRING::from(&t.title))?;
        shown.MusicProperties()?.SetArtist(&HSTRING::from(&t.artist))?;
        if !t.art.is_empty() { shown.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(&t.art))?)?)? }
        shown.Update()?;
        self.status(true);
        Ok(())
    }
}
