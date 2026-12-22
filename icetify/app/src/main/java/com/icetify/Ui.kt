package com.icetify

import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

val Backdrop = Brush.verticalGradient(listOf(Color(0xFF231B4A), Color(0xFF05050A), Color(0xFF07202E)))

fun Modifier.glass(): Modifier = this.clip(RoundedCornerShape(26.dp))
    .background(Brush.verticalGradient(listOf(Color(0x30FFFFFF), Color(0x10FFFFFF))))
    .border(1.dp, Color(0x33FFFFFF), RoundedCornerShape(26.dp))

@Composable
fun Art(url: String, modifier: Modifier) {
    Box(modifier.clip(RoundedCornerShape(18.dp))
        .background(Brush.linearGradient(listOf(Color(0xFF4FA8E8), Color(0xFF7B5CE0))))) {
        AsyncImage(url.ifEmpty { null }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}

@Composable
fun TrackRow(track: Track, onClick: () -> Unit, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit) {
    Row(modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Art(track.art, Modifier.size(54.dp))
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(track.title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(track.artist, color = Color.Gray, maxLines = 1, fontSize = 13.sp)
        }
        actions()
    }
}

@Composable
fun Home(player: MediaController?) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    var favorites by remember { mutableStateOf(decode(prefs.getString("favs", "[]")!!)) }
    var recent by remember { mutableStateOf(decode(prefs.getString("recent", "[]")!!)) }
    var tab by remember { mutableStateOf("Trending") }
    var query by remember { mutableStateOf("") }
    var playlists by remember { mutableStateOf(decodePlaylists(prefs.getString("playlists", "[]")!!)) }
    var open by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<Track?>(null) }
    fun save(list: List<Playlist>) {
        playlists = list
        prefs.edit().putString("playlists", encodePlaylists(list)).apply()
    }
    var online by remember { mutableStateOf(emptyList<Track>()) }
    var status by remember { mutableStateOf("Loading…") }
    var retry by remember { mutableIntStateOf(0) }
    var full by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    var tick by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(500); tick++ } }

    val saved = query.isBlank() && (tab == "Favorites" || tab == "Recent" || tab == "Playlists")
    LaunchedEffect(tab, query, retry) {
        if (saved) return@LaunchedEffect
        online = emptyList()
        status = "Loading…"
        if (query.isNotBlank()) delay(400)
        val path = when {
            query.isNotBlank() -> "tracks/search?query=${Uri.encode(query)}"
            tab == "Trending" -> "tracks/trending?time=week"
            else -> "tracks/trending?time=week&genre=${Uri.encode(tab)}"
        }
        val result = withContext(Dispatchers.IO) { runCatching { fetch(path) } }
        online = result.getOrDefault(emptyList())
        status = if (result.isFailure) "Couldn't load. Tap to retry." else "No songs found"
    }
    val inPlaylists = saved && tab == "Playlists"
    val shown = when {
        !saved -> online
        tab == "Favorites" -> favorites
        tab == "Recent" -> recent
        else -> playlists.find { it.name == open }?.tracks ?: emptyList()
    }
    fun play(start: Int, shuffle: Boolean) {
        player?.run {
            shuffleModeEnabled = shuffle
            setMediaItems(shown.map { it.toMediaItem() }, start, 0L)
            prepare(); play()
        }
    }

    val item = if (tick >= 0) player?.currentMediaItem else null
    val current = item?.toTrack()
    LaunchedEffect(current?.id) {
        if (current != null) {
            recent = (listOf(current) + recent.filter { it.id != current.id }).take(30)
            prefs.edit().putString("recent", encode(recent)).apply()
        }
    }
    fun toggle(t: Track) {
        favorites = if (favorites.any { it.id == t.id }) favorites.filter { it.id != t.id } else listOf(t) + favorites
        prefs.edit().putString("favs", encode(favorites)).apply()
    }
    fun heart(t: Track) = if (favorites.any { it.id == t.id }) "♥" else "♡"

    if (full && player != null && current != null) {
        BackHandler { full = false }
        NowPlaying(current, player, tick, heart(current), { toggle(current) }, { full = false })
        return
    }
    BackHandler(inPlaylists && open != null) { open = null }
    menu?.let { t ->
        SongMenu(t, playlists, { menu = null },
            onPlayNext = { player?.run { addMediaItem(if (mediaItemCount == 0) 0 else currentMediaItemIndex + 1, t.toMediaItem()) } },
            onQueue = { player?.addMediaItem(t.toMediaItem()) },
            onArtist = { query = t.artist },
            onAdd = { name ->
                val old = playlists.find { it.name == name }
                val new = Playlist(name, ((old?.tracks ?: emptyList()) + t).distinctBy { it.id })
                save(if (old == null) playlists + new else playlists.map { if (it.name == name) new else it })
            })
    }
    Column(Modifier.fillMaxSize().background(Backdrop).safeDrawingPadding().padding(16.dp)) {
        Text("ICETIFY", fontSize = 34.sp, fontWeight = FontWeight.Black, color = Color.White)
        OutlinedTextField(query, { query = it }, Modifier.fillMaxWidth(), singleLine = true,
            placeholder = { Text("Search online songs") }, shape = RoundedCornerShape(22.dp))
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("Trending", "Electronic", "Hip-Hop/Rap", "Pop", "Lo-Fi", "Favorites", "Recent", "Playlists").forEach {
                FilterChip(tab == it, { tab = it; query = ""; open = null }, { Text(it) })
            }
        }
        LazyColumn(Modifier.weight(1f), state = list) {
            if (inPlaylists && open == null) items(playlists, key = { "p:" + it.name }) { pl ->
                Row(Modifier.fillMaxWidth().padding(vertical = 6.dp).glass().clickable { open = pl.name }.padding(16.dp)) {
                    Text(pl.name, Modifier.weight(1f), color = Color.White, fontWeight = FontWeight.Bold)
                    Text("${pl.tracks.size} songs", color = Color.Gray)
                }
            }
            if (inPlaylists && open != null) item {
                Row {
                    TextButton({ open = null }) { Text("‹ Back") }
                    TextButton({ play(0, false) }, enabled = shown.isNotEmpty()) { Text("Play") }
                    TextButton({ play(shown.indices.random(), true) }, enabled = shown.isNotEmpty()) { Text("Shuffle") }
                    TextButton({ save(playlists.filter { it.name != open }); open = null }) { Text("Delete") }
                }
            }
            if (shown.isEmpty() && !(inPlaylists && open == null && playlists.isNotEmpty())) item {
                Text(if (inPlaylists) "Tap ⋯ on any song to add it to a playlist" else if (saved) "Nothing here yet" else status, color = Color.Gray,
                    modifier = Modifier.clickable { retry++ }.padding(16.dp))
            }
            items(shown, key = { it.id }) { t ->
                TrackRow(t, { play(shown.indexOf(t), player?.shuffleModeEnabled == true) }, Modifier.animateItem()) {
                    TextButton({ toggle(t) }) { Text(heart(t), fontSize = 22.sp) }
                    TextButton({ menu = t }) { Text("⋯", fontSize = 22.sp) }
                    if (inPlaylists) TextButton({
                        save(playlists.map { p -> if (p.name == open) p.copy(tracks = p.tracks.filter { it.id != t.id }) else p })
                    }) { Text("✕") }
                }
            }
        }
        if (current != null && player != null) {
            Box(Modifier.animateContentSize().glass().padding(horizontal = 10.dp)) {
                TrackRow(current, { full = true }) {
                    TextButton({ if (player.isPlaying) player.pause() else { player.prepare(); player.play() } }) {
                        Text(if (player.isPlaying) "⏸" else "▶", fontSize = 26.sp)
                    }
                }
            }
        }
    }
}

