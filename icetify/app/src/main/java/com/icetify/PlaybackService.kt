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

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        timer.removeCallbacksAndMessages(null)
        session?.run { player.release(); release() }
        session = null
        super.onDestroy()
    }
}
