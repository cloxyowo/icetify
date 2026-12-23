package com.icetify

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject

data class Playlist(val name: String, val tracks: List<Track>, val art: String = "") {
    val cover get() = art.ifEmpty { tracks.firstOrNull { it.art.isNotEmpty() }?.art.orEmpty() }
}

fun decodePlaylists(text: String): List<Playlist> {
    val a = JSONArray(text)
    return (0 until a.length()).map { a.getJSONObject(it) }
        .map { Playlist(it.getString("name"), decode(it.getJSONArray("tracks").toString()), it.optString("art")) }
}

fun encodePlaylists(list: List<Playlist>): String = JSONArray(list.map {
    JSONObject().put("name", it.name).put("art", it.art).put("tracks", JSONArray(encode(it.tracks)))
}).toString()

@Composable
fun SongMenu(
    track: Track, playlists: List<Playlist>, onClose: () -> Unit, onPlayNext: () -> Unit,
    onQueue: () -> Unit, onRadio: () -> Unit, onDislike: () -> Unit, onArtist: () -> Unit, onRemove: (() -> Unit)?, onAdd: (String) -> Unit
) {
    var name by remember { mutableStateOf("") }
    @OptIn(ExperimentalMaterial3Api::class)
    ModalBottomSheet(onDismissRequest = onClose, containerColor = Color(0xF2141A2C)) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            TrackRow(track, {}) {}
            @Composable
            fun action(label: String, run: () -> Unit) =
                TextButton({ run(); onClose() }, Modifier.fillMaxWidth()) { Text(label, Modifier.fillMaxWidth()) }
            action("Play next", onPlayNext)
            action("Add to queue", onQueue)
            action("Start radio", onRadio)
            action("Not for me", onDislike)
            if (Offline.has(track.id)) action("Remove download") { Offline.remove(listOf(track)) }
            else if (Offline.wanted(track.id)) action("Cancel download") { Offline.remove(listOf(track)) }
            else action("Download") { Offline.add(listOf(track)) }
            action("More from ${track.artist}", onArtist)
            if (onRemove != null) action("Remove from this playlist", onRemove)
            HorizontalDivider()
            playlists.forEach { p -> action("Add to ${p.name}") { onAdd(p.name) } }
            OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(), singleLine = true,
                label = { Text("New playlist") })
            TextButton({ onAdd(name.trim()); onClose() }, enabled = name.isNotBlank()) { Text("Create and add") }
        }
    }
}
