package com.icetify

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject

data class Playlist(val name: String, val tracks: List<Track>)

fun decodePlaylists(text: String): List<Playlist> {
    val a = JSONArray(text)
    return (0 until a.length()).map { a.getJSONObject(it) }
        .map { Playlist(it.getString("name"), decode(it.getJSONArray("tracks").toString())) }
}

fun encodePlaylists(list: List<Playlist>): String = JSONArray(list.map {
    JSONObject().put("name", it.name).put("tracks", JSONArray(encode(it.tracks)))
}).toString()

@Composable
fun SongMenu(
    track: Track, playlists: List<Playlist>, onClose: () -> Unit, onPlayNext: () -> Unit,
    onQueue: () -> Unit, onArtist: () -> Unit, onAdd: (String) -> Unit
) {
    var name by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onClose,
        confirmButton = { TextButton(onClose) { Text("Close") } },
        title = { Text(track.title, maxLines = 1) },
        text = {
            Column(Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState())) {
                TextButton({ onPlayNext(); onClose() }) { Text("Play next") }
                TextButton({ onQueue(); onClose() }) { Text("Add to queue") }
                TextButton({ onArtist(); onClose() }) { Text("More from ${track.artist}") }
                HorizontalDivider()
                playlists.forEach { p ->
                    TextButton({ onAdd(p.name); onClose() }) { Text("Add to ${p.name}") }
                }
                OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("New playlist") })
                TextButton({ onAdd(name.trim()); onClose() }, enabled = name.isNotBlank()) { Text("Create and add") }
            }
        }
    )
}
