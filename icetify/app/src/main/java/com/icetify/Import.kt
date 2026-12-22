package com.icetify

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

private val spotify = Regex("""(?:open\.spotify\.com/(?:intl-[\w-]+/)?(?:embed/)?|spotify:)(playlist|album)[/:]([A-Za-z0-9]+)""")
private val youtubeList = Regex("""(?:youtube\.com|youtu\.be)/\S*[?&]list=([A-Za-z0-9_-]+)""")

/** Reads a Spotify or YouTube playlist link. Blocking. */
fun importPlaylist(link: String): Playlist {
    val found = spotify.find(link)?.let { fromSpotify(it.groupValues[1], it.groupValues[2]) }
        ?: youtubeList.find(link)?.let { YouTube.playlist(it.groupValues[1]) }
        ?: throw IllegalArgumentException("Paste a Spotify or YouTube playlist link")
    val tracks = found.tracks.distinctBy { it.id }
    require(tracks.isNotEmpty()) { "No songs found. Is the playlist public?" }
    return found.copy(tracks = tracks)
}

/** The public embed page needs no account, but lists only the first 100 or so songs. */
private fun fromSpotify(type: String, id: String): Playlist {
    val c = URL("https://open.spotify.com/embed/$type/$id").openConnection() as HttpURLConnection
    val html = try {
        c.connectTimeout = 15000
        c.readTimeout = 15000
        c.setRequestProperty("User-Agent", "Mozilla/5.0")
        c.inputStream.bufferedReader().use { it.readText() }
    } finally {
        c.disconnect()
    }
    val json = Regex("""<script id="__NEXT_DATA__"[^>]*>(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)
        .find(html)?.groupValues?.get(1) ?: error("Spotify changed its page, so import failed")
    val entity = JSONObject(json).getJSONObject("props").getJSONObject("pageProps")
        .getJSONObject("state").getJSONObject("data").getJSONObject("entity")
    val list = entity.getJSONArray("trackList")
    // These ids aren't YouTube ids, so each song is looked up by name when first played
    val tracks = (0 until list.length()).map { list.getJSONObject(it) }.map {
        Track(it.getString("uri"), it.getString("title"), it.optString("subtitle").replace('\u00a0', ' '),
            "", it.optBoolean("isExplicit"))
    }
    return Playlist(entity.optString("name").ifBlank { "Spotify playlist" }, tracks)
}

@Composable
fun ImportDialog(onClose: () -> Unit, onImport: (Playlist) -> Unit) {
    var link by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    AlertDialog(onClose,
        title = { Text("Import playlist") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(link, { link = it; problem = null }, singleLine = true,
                    label = { Text("Spotify or YouTube link") })
                Text(problem ?: "The playlist must be public or unlisted. Spotify gives about the first 100 songs.")
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        },
        confirmButton = {
            TextButton({
                busy = true
                scope.launch {
                    val result = withContext(Dispatchers.IO) { runCatching { importPlaylist(link.trim()) } }
                    busy = false
                    result.onSuccess { onImport(it); onClose() }.onFailure {
                        android.util.Log.e("Icetify", "Import failed", it)
                        problem = if (it is IllegalArgumentException) it.message else "Couldn't import that playlist"
                    }
                }
            }, enabled = !busy && link.isNotBlank()) { Text("Import") }
        },
        dismissButton = { TextButton(onClose) { Text("Cancel") } })
}
