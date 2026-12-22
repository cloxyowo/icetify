package com.icetify

import android.net.Uri
import android.app.PendingIntent
import android.content.Intent
import android.os.*
import androidx.media3.session.*
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import android.util.Log
import android.widget.Toast
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper
import java.io.IOException
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val audio = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build()
        val http = DefaultHttpDataSource.Factory()
            .setUserAgent(YoutubeParsingHelper.getVisionOsUserAgent(null))
            .setAllowCrossProtocolRedirects(true)
        // Runs on the loading thread, so blocking network calls are fine here
        val youtube = ResolvingDataSource.Factory(http) { spec ->
            if (spec.uri.scheme != "icetify") spec else try {
                spec.withUri(Uri.parse(YouTube.streamUrl(spec.uri.lastPathSegment!!,
                    spec.uri.getQueryParameter("q").orEmpty())))
            } catch (e: Exception) {
                throw IOException("Couldn't get YouTube stream", e)
            }
        }
        val player = ExoPlayer.Builder(this)
            .setMediaSourceFactory(DefaultMediaSourceFactory(youtube))
            .setAudioAttributes(audio, true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        // Stream links can expire or be rejected: fetch a fresh one and retry once
        player.addListener(object : Player.Listener {
            private var retried: String? = null
            override fun onPlayerError(error: PlaybackException) {
                Log.e("Icetify", "Playback failed", error)
                val id = player.currentMediaItem?.mediaId ?: return
                YouTube.forget(id)
                if (retried != id) {
                    retried = id
                    player.prepare()
                } else {
                    Toast.makeText(this@PlaybackService, "Couldn't play this song", Toast.LENGTH_SHORT).show()
                }
            }
        })
        setMediaNotificationProvider(DefaultMediaNotificationProvider.Builder(this).build()
            .apply { setSmallIcon(R.drawable.ic_stat) })
        val shuffle = SessionCommand("shuffle", Bundle.EMPTY)
        val repeat = SessionCommand("repeat", Bundle.EMPTY)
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
        Cast.onChange = { old ->
            if (old?.routeId != null) GoogleCast.disconnect()
            else if (old != null) network.execute { runCatching { Cast.send(old, "Stop") } }
            Cast.device?.let { if (it.routeId != null) GoogleCast.connect(this, it) }
            player.volume = if (Cast.device == null) 1f else 0f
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
        timer.post(object : Runnable {
            override fun run() {
                if (sleepAt != 0L && SystemClock.elapsedRealtime() >= sleepAt) { sleepAt = 0L; player.pause() }
                timer.postDelayed(this, 5000)
            }
        })
        session = MediaSession.Builder(this, player).setCallback(object : MediaSession.Callback {
            override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo) =
                MediaSession.ConnectionResult.AcceptedResultBuilder(session).setAvailableSessionCommands(
                    MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon().add(shuffle).add(repeat).build()
                ).build()
            override fun onCustomCommand(session: MediaSession, controller: MediaSession.ControllerInfo,
                                         customCommand: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
                if (customCommand == shuffle) player.shuffleModeEnabled = !player.shuffleModeEnabled
                if (customCommand == repeat) player.repeatMode = (player.repeatMode + 1) % 3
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
    }
    private val timer = Handler(Looper.getMainLooper())
    private val network = java.util.concurrent.Executors.newSingleThreadExecutor()

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        Discord.detach()
        timer.removeCallbacksAndMessages(null)
        Cast.select(null)
        Cast.onChange = null
        Cast.close()
        network.shutdown()
        session?.run { player.release(); release() }
        session = null
        super.onDestroy()
    }
}
