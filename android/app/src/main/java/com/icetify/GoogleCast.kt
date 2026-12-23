package com.icetify

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.mediarouter.media.MediaRouteSelector
import androidx.mediarouter.media.MediaRouter
import com.google.android.gms.cast.*
import com.google.android.gms.cast.framework.*
import com.google.android.gms.cast.framework.media.CastMediaOptions
import com.google.android.gms.cast.framework.media.RemoteMediaClient
import com.google.android.gms.common.images.WebImage

private const val RECEIVER = CastMediaControlIntent.DEFAULT_MEDIA_RECEIVER_APPLICATION_ID

class CastOptionsProvider : OptionsProvider {
    // The app already has its own notification and media session
    override fun getCastOptions(context: Context): CastOptions = CastOptions.Builder()
        .setReceiverApplicationId(RECEIVER)
        .setCastMediaOptions(CastMediaOptions.Builder().setMediaSessionEnabled(false).setNotificationOptions(null).build())
        .build()
    override fun getAdditionalSessionProviders(context: Context): List<SessionProvider>? = null
}

/** Android TVs and Chromecasts. Call everything here on the main thread. */
object GoogleCast {
    private val main = Handler(Looper.getMainLooper())
    private var context: CastContext? = null

    /** Lists Cast devices until the returned function is called. */
    fun discover(app: Context, onFound: (List<Device>) -> Unit): () -> Unit {
        if (!start(app)) return {}
        val router = MediaRouter.getInstance(app)
        val selector = MediaRouteSelector.Builder()
            .addControlCategory(CastMediaControlIntent.categoryForCast(RECEIVER)).build()
        fun update() = onFound(router.routes.filter { !it.isDefault && it.matchesSelector(selector) }
            .map { Device(it.name, "", it.id) })
        val callback = object : MediaRouter.Callback() {
            override fun onRouteAdded(router: MediaRouter, route: MediaRouter.RouteInfo) = update()
            override fun onRouteChanged(router: MediaRouter, route: MediaRouter.RouteInfo) = update()
            override fun onRouteRemoved(router: MediaRouter, route: MediaRouter.RouteInfo) = update()
        }
        router.addCallback(selector, callback, MediaRouter.CALLBACK_FLAG_PERFORM_ACTIVE_SCAN)
        update()
        return { router.removeCallback(callback) }
    }

    // Fails on phones without Google Play services
    @Suppress("DEPRECATION")
    private fun start(app: Context): Boolean {
        if (context == null) context = runCatching { CastContext.getSharedInstance(app.applicationContext) }.getOrNull()
        return context != null
    }

    fun connect(app: Context, d: Device) {
        val router = MediaRouter.getInstance(app)
        router.routes.find { it.id == d.routeId }?.let { router.selectRoute(it) }
    }

    fun disconnect() { context?.sessionManager?.endCurrentSession(true) }

    /** Runs once the TV's session is ready, waiting up to 20 seconds. */
    fun whenReady(d: Device, fail: () -> Unit, tries: Int = 40, run: (RemoteMediaClient, String) -> Unit) {
        if (Cast.device != d) return
        val session = context?.sessionManager?.currentCastSession
        val client = session?.remoteMediaClient
        val host = session?.castDevice?.takeIf { it.friendlyName == d.name }?.inetAddress?.hostAddress
        if (session?.isConnected == true && client != null && host != null) run(client, host)
        else if (tries > 0) main.postDelayed({ whenReady(d, fail, tries - 1, run) }, 500)
        else fail()
    }

    fun load(client: RemoteMediaClient, url: String, title: String, artist: String, art: Uri?, at: Long, play: Boolean) {
        val meta = MediaMetadata(MediaMetadata.MEDIA_TYPE_MUSIC_TRACK).apply {
            putString(MediaMetadata.KEY_TITLE, title)
            putString(MediaMetadata.KEY_ARTIST, artist)
            art?.let { addImage(WebImage(it)) }
        }
        val info = MediaInfo.Builder(url).setStreamType(MediaInfo.STREAM_TYPE_BUFFERED)
            .setContentType("audio/mp4").setMetadata(meta).build()
        client.load(MediaLoadRequestData.Builder().setMediaInfo(info).setAutoplay(play).setCurrentTime(at).build())
    }

    fun seek(client: RemoteMediaClient, ms: Long) {
        client.seek(MediaSeekOptions.Builder().setPosition(ms).build())
    }
}
