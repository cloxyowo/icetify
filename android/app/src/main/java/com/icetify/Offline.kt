package com.icetify

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.CancellationException
import kotlin.concurrent.thread

/** Songs kept on the phone. Everything but [file] is for the main thread. */
object Offline {
    /** The list of these songs; the leading space keeps it apart from playlist names, which are trimmed. */
    const val LIST = " downloaded"
    private const val PART = 4L * 1024 * 1024

    var songs by mutableStateOf(emptyList<Track>())
        private set
    var waiting by mutableStateOf(emptyList<Track>())
        private set
    /** Of the first one waiting, in percent. */
    var progress by mutableIntStateOf(0)
        private set

    @Volatile private var folder: File? = null
    private lateinit var app: Context
    private val main = Handler(Looper.getMainLooper())
    private var working = false
    private var stuck = false

    private fun prefs() = app.getSharedPreferences("icetify", Context.MODE_PRIVATE)

    fun init(context: Context) {
        if (folder != null) return
        app = context.applicationContext
        // Not part of phone backups, which have little room
        folder = File(app.noBackupFilesDir, "songs").apply { mkdirs() }
        fun read(key: String) = runCatching { decode(prefs().getString(key, "[]")!!) }.getOrDefault(emptyList())
        songs = read("offline").filter { file(it.id) != null }
        waiting = read("offlineWaiting")
        songs.forEach { if (prefs().contains("loud_${it.id}")) YouTube.remember(it.id, prefs().getFloat("loud_${it.id}", 0f)) }
        next()
    }

    private fun place(id: String) = File(folder, id.replace(Regex("[^A-Za-z0-9_-]"), "_"))

    /** The song on this phone, if it is here. */
    fun file(id: String): File? = if (folder == null) null else place(id).takeIf { it.isFile }

    fun has(id: String) = songs.any { it.id == id }
    fun wanted(id: String) = waiting.any { it.id == id }
    fun megabytes() = songs.sumOf { place(it.id).length() } / 1_000_000

    private fun save() = prefs().edit().putString("offline", encode(songs)).putString("offlineWaiting", encode(waiting)).apply()

    fun add(tracks: List<Track>) {
        waiting = waiting + tracks.filter { !has(it.id) && !wanted(it.id) }.distinctBy { it.id }
        stuck = false
        save()
        next()
    }

    fun remove(tracks: List<Track>) {
        val ids = tracks.map { it.id }.toSet()
        val edit = prefs().edit()
        songs.filter { it.id in ids }.forEach { place(it.id).delete(); edit.remove("loud_${it.id}") }
        edit.apply()
        songs = songs.filter { it.id !in ids }
        waiting = waiting.filter { it.id !in ids }
        save()
    }

    /** One at a time. What is left when the app closes goes on the next time it opens. */
    private fun next() {
        val track = waiting.firstOrNull() ?: return
        if (working) return
        working = true
        progress = 0
        thread {
            val problem = runCatching { fetch(track) }.exceptionOrNull()
            main.post {
                working = false
                done(track, problem)
            }
        }
    }

    private fun done(track: Track, problem: Throwable?) {
        when {
            !wanted(track.id) -> place(track.id).delete() // removed in the meantime
            problem == null -> {
                waiting = waiting.filter { it.id != track.id }
                songs = listOf(track) + songs
                stuck = false
                YouTube.loudness(track.id)?.let { prefs().edit().putFloat("loud_${track.id}", it).apply() }
            }
            problem is IOException || problem is ReCaptchaException -> {
                Log.e("Icetify", "Download failed", problem)
                // Probably no connection, so the others would fail too
                if (!stuck) say("Couldn't download ${track.title}. Trying again later.")
                stuck = true
                main.postDelayed({ next() }, 60_000)
                return
            }
            problem is CancellationException -> {} // removed and added again
            else -> {
                Log.e("Icetify", "Download failed", problem)
                waiting = waiting.filter { it.id != track.id }
                say("Couldn't download ${track.title}")
            }
        }
        save()
        next()
    }

    private fun say(text: String) = Toast.makeText(app, text, Toast.LENGTH_SHORT).show()

    private fun fetch(track: Track) {
        val part = File(folder, "${place(track.id).name}.part")
        try {
            try { load(track, part) } catch (e: IOException) {
                // The link may have expired
                YouTube.forget(track.id)
                load(track, part)
            }
            if (!part.renameTo(place(track.id))) throw IOException("Couldn't save the song")
        } finally {
            part.delete()
        }
    }

    /** In parts, because YouTube slows down whoever asks for a whole song. */
    private fun load(track: Track, part: File) {
        val address = YouTube.streamUrl(track.id, "${track.title} ${track.artist}")
        part.outputStream().use { out ->
            val buffer = ByteArray(64 * 1024)
            var at = 0L
            var size = 1L
            while (at < size) {
                val from = at
                val c = URL(address).openConnection() as HttpURLConnection
                try {
                    c.connectTimeout = 15000
                    c.readTimeout = 15000
                    c.setRequestProperty("User-Agent", YoutubeParsingHelper.getVisionOsUserAgent(null))
                    c.setRequestProperty("Accept-Encoding", "identity")
                    c.setRequestProperty("Range", "bytes=$from-${from + PART - 1}")
                    if (c.responseCode != 206) throw IOException("YouTube answered ${c.responseCode}")
                    size = c.getHeaderField("Content-Range")?.substringAfterLast('/')?.toLongOrNull()
                        ?: throw IOException("YouTube didn't say how long the song is")
                    c.inputStream.use { input ->
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            if (!wanted(track.id)) throw CancellationException()
                            out.write(buffer, 0, n)
                            at += n
                            progress = (at * 100 / size).toInt()
                        }
                    }
                } finally {
                    c.disconnect()
                }
                if (at == from) throw IOException("The song stopped early")
            }
        }
    }
}
