package com.icetify

import android.net.Uri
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
        session = MediaSession.Builder(this, player).setCallback(object : MediaSession.Callback {
            override fun onAddMediaItems(
                mediaSession: MediaSession,
                controller: MediaSession.ControllerInfo,
                mediaItems: MutableList<MediaItem>
            ): ListenableFuture<MutableList<MediaItem>> = Futures.immediateFuture(
                mediaItems.map { it.buildUpon().setUri(it.requestMetadata.mediaUri).build() }.toMutableList()
            )
        }).build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        session?.run { player.release(); release() }
        session = null
        super.onDestroy()
    }
}
