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

    /** The last cover loaded, so button presses don't flash a placeholder. */
    @Volatile private var cached: Pair<String, Bitmap>? = null

    fun refresh(context: Context) {
        val app = context.applicationContext
        val manager = AppWidgetManager.getInstance(app)
        val ids = manager.getAppWidgetIds(ComponentName(app, NowPlayingWidget::class.java))
        if (ids.isEmpty()) return
        val track = current(app)
        val festive = prefs(app).getBoolean("festive", false)
        fun show(art: Bitmap?) = ids.forEach { id ->
            val (w, h) = size(app, manager, id, 320, 120)
            manager.updateAppWidget(id, RemoteViews(app.packageName, R.layout.widget_now).apply {
                setImageViewBitmap(R.id.back, WidgetArt.glass(app, w, h, art, festive))
                setImageViewBitmap(R.id.art, WidgetArt.cover(app, 80, art))
                setTextViewText(R.id.title, track?.title ?: "Icetify")
                setTextViewText(R.id.artist, track?.artist?.removeSuffix(" - Topic") ?: "Tap to pick a song")
                setImageViewResource(R.id.play, if (playing) R.drawable.w_pause_dark else R.drawable.w_play_dark)
                setContentDescription(R.id.play, if (playing) "Pause" else "Play")
                setOnClickPendingIntent(R.id.root, open(app))
                setOnClickPendingIntent(R.id.prev, if (track == null) open(app) else command(app, PREV))
                setOnClickPendingIntent(R.id.play, if (track == null) open(app) else command(app, TOGGLE))
                setOnClickPendingIntent(R.id.next, if (track == null) open(app) else command(app, NEXT))
            })
        }
        val url = track?.art.orEmpty()
        val ready = cached?.takeIf { it.first == url }?.second
        show(ready)
        if (ready == null && url.isNotEmpty()) withArt(app, url) {
            cached = url to it
            if (current(app)?.id == track?.id) show(it)
        }
    }

    /** Widgets know their playlist by its name. */
    fun rename(context: Context, old: String, new: String) {
        val edit = prefs(context).edit()
        prefs(context).all.forEach { (key, value) -> if (key.startsWith("widget_") && value == old) edit.putString(key, new) }
        edit.apply()
    }

    fun refreshLists(context: Context) {
        val app = context.applicationContext
        AppWidgetManager.getInstance(app).getAppWidgetIds(ComponentName(app, PlaylistWidget::class.java))
            .forEach { refreshList(app, it) }
    }

    fun refreshList(context: Context, id: Int) {
        val app = context.applicationContext
        val manager = AppWidgetManager.getInstance(app)
        val list = prefs(app).getString("widget_$id", null) ?: return
        val url = if (list == FAVORITES) tracks(app, list).firstOrNull { it.art.isNotEmpty() }?.art.orEmpty()
            else runCatching {
                decodePlaylists(prefs(app).getString("playlists", "[]")!!).find { it.name == list }?.cover
            }.getOrNull().orEmpty()
        fun show(art: Bitmap?) {
            val (w, h) = size(app, manager, id, 160, 160)
            manager.updateAppWidget(id, RemoteViews(app.packageName, R.layout.widget_list).apply {
                setImageViewBitmap(R.id.back, WidgetArt.poster(app, w, h, art))
                setTextViewText(R.id.title, if (list == FAVORITES) "Favorites" else list)
                setOnClickPendingIntent(R.id.root, command(app, PLAY_LIST, id, list))
            })
        }
        show(null)
        if (url.isNotEmpty()) withArt(app, url) { show(it) }
    }

    /** Widget size in dp, held upright. */
    private fun size(context: Context, manager: AppWidgetManager, id: Int, width: Int, height: Int): Pair<Int, Int> {
        val options = manager.getAppWidgetOptions(id)
        val w = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
        val h = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
        return (if (w > 0) w.coerceAtMost(500) else width) to (if (h > 0) h.coerceAtMost(500) else height)
    }

    private fun withArt(context: Context, url: String, use: (Bitmap) -> Unit) {
        thread {
            runCatching {
                val request = ImageRequest.Builder(context).data(url).size(384).allowHardware(false).build()
                val image = runBlocking { SingletonImageLoader.get(context).execute(request) }.image
                if (image != null) use(image.toBitmap())
            }
        }
    }
}

class NowPlayingWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = Widgets.refresh(context)

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        Widgets.refresh(context)
}

class PlaylistWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
        ids.forEach { Widgets.refreshList(context, it) }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        Widgets.refreshList(context, id)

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
