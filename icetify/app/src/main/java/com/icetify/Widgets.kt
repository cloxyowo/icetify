package com.icetify

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.widget.RemoteViews
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.allowHardware
import coil3.toBitmap
import kotlinx.coroutines.runBlocking
import kotlin.concurrent.thread

object Widgets {
    const val TOGGLE = "com.icetify.widget.TOGGLE"
    const val NEXT = "com.icetify.widget.NEXT"
    const val PREV = "com.icetify.widget.PREV"
    const val PLAY_LIST = "com.icetify.widget.PLAY_LIST"
    /** Stands for Favorites; the leading space keeps it apart from playlist names, which are trimmed. */
    const val FAVORITES = " favorites"

    @Volatile var playing = false

    private fun prefs(context: Context) = context.getSharedPreferences("icetify", Context.MODE_PRIVATE)

    fun tracks(context: Context, list: String?): List<Track> = runCatching {
        if (list == FAVORITES) decode(prefs(context).getString("favs", "[]")!!)
        else decodePlaylists(prefs(context).getString("playlists", "[]")!!).find { it.name == list }?.tracks.orEmpty()
    }.getOrDefault(emptyList())

    private fun current(context: Context): Track? = runCatching {
        decode(prefs(context).getString("queue", "[]")!!).getOrNull(prefs(context).getInt("queueIndex", 0))
    }.getOrNull()

    private fun open(context: Context) = PendingIntent.getActivity(context, 0,
        Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)

    private fun command(context: Context, action: String, id: Int = 0, list: String? = null) =
        PendingIntent.getService(context, id,
            Intent(context, PlaybackService::class.java).setAction(action)
                .setData(Uri.parse("icetify://widget/$id/$action")).putExtra("list", list),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    fun refresh(context: Context) {
        val manager = AppWidgetManager.getInstance(context)
        val ids = manager.getAppWidgetIds(ComponentName(context, NowPlayingWidget::class.java))
        if (ids.isEmpty()) return
        val app = context.applicationContext
        val track = current(app)
        fun views(art: Bitmap?) = RemoteViews(app.packageName, R.layout.widget_now).apply {
            setTextViewText(R.id.title, track?.title ?: "Icetify")
            setTextViewText(R.id.artist, track?.artist ?: "Tap to pick a song")
            if (art != null) setImageViewBitmap(R.id.art, art) else setImageViewResource(R.id.art, R.drawable.ic_launcher)
            setImageViewResource(R.id.play, if (playing) R.drawable.w_pause else R.drawable.w_play)
            setContentDescription(R.id.play, if (playing) "Pause" else "Play")
            setOnClickPendingIntent(R.id.root, open(app))
            setOnClickPendingIntent(R.id.prev, if (track == null) open(app) else command(app, PREV))
            setOnClickPendingIntent(R.id.play, if (track == null) open(app) else command(app, TOGGLE))
            setOnClickPendingIntent(R.id.next, if (track == null) open(app) else command(app, NEXT))
        }
        manager.updateAppWidget(ids, views(null))
        if (track != null && track.art.isNotEmpty()) withArt(app, track.art) {
            if (current(app)?.id == track.id) manager.updateAppWidget(ids, views(it))
        }
    }

    fun refreshList(context: Context, id: Int) {
        val app = context.applicationContext
        val manager = AppWidgetManager.getInstance(app)
        val list = prefs(app).getString("widget_$id", null) ?: return
        val first = tracks(app, list).firstOrNull()
        fun views(art: Bitmap?) = RemoteViews(app.packageName, R.layout.widget_list).apply {
            setTextViewText(R.id.title, if (list == FAVORITES) "Favorites" else list)
            if (art != null) setImageViewBitmap(R.id.art, art) else setImageViewResource(R.id.art, R.drawable.ic_launcher)
            setOnClickPendingIntent(R.id.root, command(app, PLAY_LIST, id, list))
        }
        manager.updateAppWidget(id, views(null))
        if (first != null && first.art.isNotEmpty()) withArt(app, first.art) { manager.updateAppWidget(id, views(it)) }
    }

    private fun withArt(context: Context, url: String, use: (Bitmap) -> Unit) {
        thread {
            runCatching {
                val request = ImageRequest.Builder(context).data(url).size(256).allowHardware(false).build()
                val image = runBlocking { SingletonImageLoader.get(context).execute(request) }.image
                if (image != null) use(image.toBitmap())
            }
        }
    }
}

class NowPlayingWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = Widgets.refresh(context)
}

class PlaylistWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
        ids.forEach { Widgets.refreshList(context, it) }

    override fun onDeleted(context: Context, ids: IntArray) {
        val edit = context.getSharedPreferences("icetify", Context.MODE_PRIVATE).edit()
        ids.forEach { edit.remove("widget_$it") }
        edit.apply()
    }
}

/** Shown when a playlist widget is added: choose what it plays. */
class PlaylistWidgetSetup : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        val result = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
        setResult(RESULT_CANCELED, result)
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID) return finish()
        val prefs = getSharedPreferences("icetify", Context.MODE_PRIVATE)
        val names = runCatching { decodePlaylists(prefs.getString("playlists", "[]")!!) }
            .getOrDefault(emptyList()).map { it.name }
        fun pick(list: String) {
            prefs.edit().putString("widget_$id", list).apply()
            Widgets.refreshList(this, id)
            setResult(RESULT_OK, result)
            finish()
        }
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    Column(Modifier.safeDrawingPadding().verticalScroll(rememberScrollState()).padding(20.dp)) {
                        Text("Which playlist?", style = MaterialTheme.typography.headlineSmall)
                        TextButton({ pick(Widgets.FAVORITES) }, Modifier.fillMaxWidth()) { Text("Favorites") }
                        names.forEach { name ->
                            TextButton({ pick(name) }, Modifier.fillMaxWidth()) { Text(name) }
                        }
                    }
                }
            }
        }
    }
}
