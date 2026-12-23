package com.icetify

import android.net.Uri
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.os.*
import androidx.media3.session.*
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import android.util.Log
import android.widget.Toast
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper
import java.io.IOException
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlin.concurrent.thread

/** Adds songs that go with the one in the queue; "id" says which one that is. */
const val RADIO = "radio"

class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        Offline.init(this)
        Sound.load(this)
        Taste.init(this)
        val audio = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build()
        val http = DefaultHttpDataSource.Factory()
            .setUserAgent(YoutubeParsingHelper.getVisionOsUserAgent(null))
            .setAllowCrossProtocolRedirects(true)
        // Runs on the loading thread, so blocking network calls are fine here
        val youtube = ResolvingDataSource.Factory(DefaultDataSource.Factory(this, http)) { spec ->
            if (spec.uri.scheme != "icetify") spec else try {
                val id = spec.uri.lastPathSegment!!
                val here = Offline.file(id)
                spec.withUri(if (here != null) Uri.fromFile(here)
                    else Uri.parse(YouTube.streamUrl(id, spec.uri.getQueryParameter("q").orEmpty())))
            } catch (e: Exception) {
                throw IOException("Couldn't get YouTube stream", e)
            }
        }
        val renderers = object : DefaultRenderersFactory(this) {
            override fun buildAudioSink(context: Context, enableFloatOutput: Boolean,
                                        enableAudioOutputPlaybackParams: Boolean): AudioSink =
                DefaultAudioSink.Builder(context).setAudioProcessors(arrayOf(SoundProcessor())).build()
        }
        val player = ExoPlayer.Builder(this, renderers)
            .setMediaSourceFactory(DefaultMediaSourceFactory(youtube))
            .setAudioAttributes(audio, true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        // Stream links can expire or be rejected: fetch a fresh one and retry once, then move on
        player.addListener(object : Player.Listener {
            private var retried: String? = null
            private var failedAt = 0L
            private var skipped = 0
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_READY) skipped = 0
            }
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) { retried = null }
            override fun onPlayerError(error: PlaybackException) {
                Log.e("Icetify", "Playback failed", error)
                val id = player.currentMediaItem?.mediaId ?: return
                YouTube.forget(id)
                // A failure well past the last one is a new problem, so it gets its own retry
                if (retried != id || player.currentPosition > failedAt + 10_000) {
                    retried = id
                    failedAt = player.currentPosition
                    player.prepare()
                } else {
                    Toast.makeText(this@PlaybackService, "Couldn't play this song", Toast.LENGTH_SHORT).show()
                    // Stop after three in a row: probably offline
                    if (player.hasNextMediaItem() && skipped++ < 2) { player.seekToNextMediaItem(); player.prepare() }
                }
            }
        })
        setMediaNotificationProvider(DefaultMediaNotificationProvider.Builder(this).build()
            .apply { setSmallIcon(R.drawable.ic_stat) })
        val shuffle = SessionCommand("shuffle", Bundle.EMPTY)
        val repeat = SessionCommand("repeat", Bundle.EMPTY)
        val radio = SessionCommand(RADIO, Bundle.EMPTY)
        fun button(icon: Int, name: String, command: SessionCommand) =
            CommandButton.Builder(icon).setDisplayName(name).setSessionCommand(command).build()
        fun buttons() = listOf(
            button(if (player.shuffleModeEnabled) CommandButton.ICON_SHUFFLE_ON else CommandButton.ICON_SHUFFLE_OFF, "Shuffle", shuffle),
            button(when (player.repeatMode) {
                Player.REPEAT_MODE_ONE -> CommandButton.ICON_REPEAT_ONE
                Player.REPEAT_MODE_ALL -> CommandButton.ICON_REPEAT_ALL
                else -> CommandButton.ICON_REPEAT_OFF
            }, "Repeat", repeat))
        player.addListener(object : Player.Listener {
            override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) { session?.setMediaButtonPreferences(buttons()) }
            override fun onRepeatModeChanged(repeatMode: Int) { session?.setMediaButtonPreferences(buttons()) }
        })
        // Network calls run in order, off the main thread
        fun remote(target: Device, work: () -> Unit) = network.execute {
            runCatching(work).onFailure {
                Log.e("Icetify", "Cast failed", it)
                timer.post {
                    if (Cast.device == target) {
                        player.pause()
                        Cast.select(null)
                        Toast.makeText(this, "Couldn't play on ${target.name}", Toast.LENGTH_LONG).show()
                    }
                }
            }
        }
        fun clock(ms: Long) = "<Unit>REL_TIME</Unit><Target>%d:%02d:%02d</Target>".format(ms / 3600000, ms / 60000 % 60, ms / 1000 % 60)
        fun lost(target: Device) {
            if (Cast.device != target) return
            player.pause()
            Cast.select(null)
            Toast.makeText(this, "Couldn't play on ${target.name}", Toast.LENGTH_LONG).show()
        }
        fun load() {
            val target = Cast.device ?: return
            val item = player.currentMediaItem ?: return
            val id = item.mediaId
            val query = item.requestMetadata.mediaUri?.getQueryParameter("q").orEmpty()
            val title = item.mediaMetadata.title?.toString().orEmpty()
            val at = player.currentPosition
            val play = player.playWhenReady
            if (target.routeId != null) {
                val meta = item.mediaMetadata
                GoogleCast.whenReady(target, { lost(target) }) { client, host ->
                    network.execute {
                        val url = runCatching { Cast.url(host, id, query) }.getOrNull()
                        timer.post {
                            // Skip if the song or device changed while we waited
                            if (url == null) lost(target)
                            else if (Cast.device == target && player.currentMediaItem?.mediaId == id)
                                GoogleCast.load(client, url, title, meta.artist?.toString().orEmpty(), meta.artworkUri,
                                    player.currentPosition, player.playWhenReady)
                        }
                    }
                }
            } else remote(target) {
                Cast.load(target, id, query, title)
                if (play) Cast.send(target, "Play", "<Speed>1</Speed>")
                // Some TVs can't seek until playback has started
                if (at > 3000) { Thread.sleep(1500); runCatching { Cast.send(target, "Seek", clock(at)) } }
            }
        }
        // Silent while another device plays; otherwise loud songs are turned down to match the rest
        fun level() {
            player.volume = when {
                Cast.device != null -> 0f
                prefs().getBoolean("even", true) -> YouTube.gain(YouTube.loudness(player.currentMediaItem?.mediaId.orEmpty()))
                else -> 1f
            }
        }
        Cast.onChange = { old ->
            if (old?.routeId != null) GoogleCast.disconnect()
            else if (old != null) network.execute { runCatching { Cast.send(old, "Stop") } }
            Cast.device?.let { if (it.routeId != null) GoogleCast.connect(this, it) }
            level()
            load()
        }
        player.addListener(object : Player.Listener {
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) = load()
            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                val target = Cast.device ?: return
                if (target.routeId != null) GoogleCast.whenReady(target, { lost(target) }) { client, _ ->
                    if (player.playWhenReady) client.play() else client.pause()
                } else remote(target) {
                    if (playWhenReady) Cast.send(target, "Play", "<Speed>1</Speed>") else Cast.send(target, "Pause")
                }
            }
            override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
                val target = Cast.device ?: return
                if (reason == Player.DISCONTINUITY_REASON_SEEK && oldPosition.mediaItemIndex == newPosition.mediaItemIndex)
                    if (target.routeId != null) GoogleCast.whenReady(target, { lost(target) }) { client, _ ->
                        GoogleCast.seek(client, newPosition.positionMs)
                    } else remote(target) { Cast.send(target, "Seek", clock(newPosition.positionMs)) }
            }
        })
        Discord.attach(this, player)
        restore(player)

        // What is played to the end and what is skipped teaches the app what someone likes
        player.addListener(object : Player.Listener {
            private var started: String? = null // songs that never began don't count
            private var long = 0L
            private fun learn(track: Track, at: Long, long: Long) {
                if (track.id != started) return
                started = null
                thread { Taste.listened(track, at, long) }
            }
            override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
                val old = oldPosition.mediaItem ?: return
                val at = oldPosition.positionMs
                if (reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION) learn(old.toTrack(), at, at)
                else if (old.mediaId != newPosition.mediaItem?.mediaId) learn(old.toTrack(), at, long)
            }
            override fun onPlayerError(error: PlaybackException) { started = null }
            override fun onEvents(player: Player, events: Player.Events) {
                val now = player.currentMediaItem ?: return
                if (player.playbackState == Player.STATE_ENDED) learn(now.toTrack(), 1L, 1L)
                else if (player.isPlaying) { started = now.mediaId; long = player.duration.coerceAtLeast(0L) }
            }
        })

        // Songs someone might like follow the last one, or a song whose radio was started
        var asked: String? = null // the song they were last looked up for
        var busy = false
        var failed = false
        var forced = false
        var starting: String? = null
        var run = 0
        fun more(force: Boolean) {
            val last = player.currentMediaItem?.toTrack() ?: return
            fun runsOut() = player.currentMediaItem?.mediaId == last.id && player.currentMediaItemIndex == player.mediaItemCount - 1
            fun wanted() = runsOut() && (forced || prefs().getBoolean("autoplay", true) &&
                player.repeatMode == Player.REPEAT_MODE_OFF && !(player.shuffleModeEnabled && player.mediaItemCount > 1))
            if (force) forced = true
            if (!wanted() || !force && !player.playWhenReady) return
            if (asked == last.id && (busy || !force)) return
            asked = last.id
            busy = true
            failed = false
            val mine = ++run
            thread {
                val found = runCatching { Taste.follow(this, last) }.onFailure { Log.e("Icetify", "Radio failed", it) }.getOrDefault(emptyList())
                timer.post {
                    if (run != mine || session == null) return@post
                    busy = false
                    if (wanted()) {
                        val queue = List(player.mediaItemCount) { player.getMediaItemAt(it).toTrack() }
                        val new = found.filter { t -> queue.none { it.id == t.id ||
                            it.title.equals(t.title, true) && it.artist.equals(t.artist, true) } }
                        failed = new.isEmpty()
                        if (failed && forced) Toast.makeText(this, "Couldn't find more songs", Toast.LENGTH_SHORT).show()
                        val ended = player.playbackState == Player.STATE_ENDED
                        player.addMediaItems(new.map { it.toMediaItem() })
                        if (ended && !failed) player.seekToNextMediaItem()
                    }
                    forced = false
                }
            }
        }
        /** The app sets the queue first, but that can arrive after the command. */
        fun startRadio() {
            if (starting == null || player.mediaItemCount != 1 || player.currentMediaItem?.mediaId != starting) return
            starting = null
            more(true)
        }
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
            if (key == "even") level()
            if (key == "autoplay") more(false)
        }
        onSetting = listener
        prefs().registerOnSharedPreferenceChangeListener(listener)
        player.addListener(object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_PLAYBACK_STATE_CHANGED)) level()
                if (events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION) && player.currentMediaItem?.mediaId != asked) {
                    asked = null; busy = false; failed = false; forced = false; run++
                }
                if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_PLAYBACK_STATE_CHANGED,
                        Player.EVENT_PLAY_WHEN_READY_CHANGED, Player.EVENT_REPEAT_MODE_CHANGED, Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED)) {
                    // One more try at the end of the song
                    if (failed && player.playbackState == Player.STATE_ENDED) { asked = null; failed = false }
                    more(false)
                    startRadio()
                }
                if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION,
                        Player.EVENT_PLAY_WHEN_READY_CHANGED, Player.EVENT_PLAYBACK_STATE_CHANGED)) {
                    persist(player, events.contains(Player.EVENT_TIMELINE_CHANGED))
                    Widgets.playing = player.playWhenReady && player.playbackState != Player.STATE_IDLE &&
                        player.playbackState != Player.STATE_ENDED
                    Widgets.refresh(this@PlaybackService)
                }
            }
        })
        timer.post(object : Runnable {
            override fun run() {
                if (sleepAt != 0L && SystemClock.elapsedRealtime() >= sleepAt) { sleepAt = 0L; player.pause() }
                if (player.isPlaying) persist(player, false)
                timer.postDelayed(this, 5000)
            }
        })
        session = MediaSession.Builder(this, player).setCallback(object : MediaSession.Callback {
            override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo) =
                MediaSession.ConnectionResult.AcceptedResultBuilder(session).setAvailableSessionCommands(
                    MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon().add(shuffle).add(repeat).add(radio).build()
                ).build()
            override fun onCustomCommand(session: MediaSession, controller: MediaSession.ControllerInfo,
                                         customCommand: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
                if (customCommand == shuffle) player.shuffleModeEnabled = !player.shuffleModeEnabled
                if (customCommand == repeat) player.repeatMode = (player.repeatMode + 1) % 3
                if (customCommand == radio) { starting = args.getString("id"); startRadio() }
                return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
            }
            override fun onAddMediaItems(
                mediaSession: MediaSession,
                controller: MediaSession.ControllerInfo,
                mediaItems: MutableList<MediaItem>
            ): ListenableFuture<MutableList<MediaItem>> = Futures.immediateFuture(
                mediaItems.map { it.buildUpon().setUri(it.requestMetadata.mediaUri).build() }.toMutableList()
            )
        }).setSessionActivity(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE)).setMediaButtonPreferences(buttons()).build()
        // Lets a widget start playback with its notification when the app isn't open
        addSession(session!!)
    }
    private val timer = Handler(Looper.getMainLooper())
    private val network = java.util.concurrent.Executors.newSingleThreadExecutor()
    private var onSetting: SharedPreferences.OnSharedPreferenceChangeListener? = null // the system doesn't keep it

    private fun prefs() = getSharedPreferences("icetify", MODE_PRIVATE)

    /** Remembers the queue so the app and widgets can pick up where you left off. */
    private fun persist(player: Player, queueChanged: Boolean) {
        val edit = prefs().edit()
        if (queueChanged) edit.putString("queue", encode(List(player.mediaItemCount) { player.getMediaItemAt(it).toTrack() }))
        edit.putInt("queueIndex", player.currentMediaItemIndex).putLong("queueAt", player.currentPosition).apply()
    }

    private fun restore(player: Player) {
        val saved = runCatching { decode(prefs().getString("queue", "[]")!!) }.getOrDefault(emptyList())
        if (saved.isEmpty()) return
        player.setMediaItems(saved.map { it.toMediaItem() },
            prefs().getInt("queueIndex", 0).coerceIn(0, saved.lastIndex), prefs().getLong("queueAt", 0L))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val result = super.onStartCommand(intent, flags, startId)
        val player = session?.player ?: return result
        fun start() { player.prepare(); player.play() }
        when (intent?.action) {
            Widgets.TOGGLE -> if (player.isPlaying) player.pause() else {
                if (player.playbackState == Player.STATE_ENDED) player.seekTo(0L)
                start()
            }
            Widgets.NEXT -> { player.seekToNext(); start() }
            Widgets.PREV -> { player.seekToPrevious(); start() }
            Widgets.PLAY_LIST -> {
                val tracks = Widgets.tracks(this, intent.getStringExtra("list"))
                if (tracks.isEmpty()) Toast.makeText(this, "That playlist is empty or gone", Toast.LENGTH_SHORT).show()
                else {
                    player.shuffleModeEnabled = true
                    player.setMediaItems(tracks.map { it.toMediaItem() }, tracks.indices.random(), 0L)
                    start()
                }
            }
        }
        return result
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        onSetting?.let { prefs().unregisterOnSharedPreferenceChangeListener(it) }
        Discord.detach()
        timer.removeCallbacksAndMessages(null)
        Cast.select(null)
        Cast.onChange = null
        Cast.close()
        network.shutdown()
        Widgets.playing = false
        session?.run { persist(player, true); Widgets.refresh(this@PlaybackService); player.release(); release() }
        session = null
        super.onDestroy()
    }
}
