package com.icetify

import android.content.Context
import android.util.Size
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

fun Modifier.glass(): Modifier = this
    .clip(RoundedCornerShape(28.dp))
    .background(Brush.verticalGradient(listOf(Color(0x30FFFFFF), Color(0x10FFFFFF))))
    .border(1.dp, Color(0x33FFFFFF), RoundedCornerShape(28.dp))

@Composable
fun Art(track: Track?, modifier: Modifier) {
    val context = LocalContext.current
    val image by produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, track?.id) {
        value = withContext(Dispatchers.IO) {
            runCatching { context.contentResolver.loadThumbnail(track!!.uri, Size(600, 600), null).asImageBitmap() }.getOrNull()
        }
    }
    Box(modifier.clip(RoundedCornerShape(18.dp))
        .background(Brush.linearGradient(listOf(Color(0xFF4FA8E8), Color(0xFF7B5CE0))))) {
        image?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}

@Composable
fun Home(tracks: List<Track>, player: MediaController?, granted: Boolean) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    var favorites by remember { mutableStateOf(prefs.getStringSet("fav", emptySet())!!.toSet()) }
    var onlyFav by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var tick by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(500); tick++ } }

    val shown = tracks.filter {
        (!onlyFav || it.id in favorites) &&
            "${it.title} ${it.artist} ${it.album}".contains(query, ignoreCase = true)
    }
    Column(Modifier.fillMaxSize()
        .background(Brush.verticalGradient(listOf(Color(0xFF17142B), Color.Black, Color(0xFF07131C))))
        .safeDrawingPadding().padding(16.dp)) {
        Text("ICETIFY", fontSize = 32.sp, fontWeight = FontWeight.Black, color = Color.White)
        OutlinedTextField(query, { query = it }, Modifier.fillMaxWidth(), singleLine = true,
            placeholder = { Text("Songs, artists, albums") }, shape = RoundedCornerShape(20.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(!onlyFav, { onlyFav = false }, { Text("All songs") })
            FilterChip(onlyFav, { onlyFav = true }, { Text("Favorites") })
        }
        LazyColumn(Modifier.weight(1f)) {
            if (shown.isEmpty()) item {
                Text(if (granted) "No music found" else "Allow audio access in Android settings, then reopen",
                    color = Color.Gray, modifier = Modifier.padding(16.dp))
            }
            items(shown, key = { it.id }) { track ->
                Row(Modifier.fillMaxWidth().clickable {
                    player?.run {
                        setMediaItems(shown.map { it.toMediaItem() }, shown.indexOf(track), 0L)
                        prepare(); play()
                    }
                }.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Art(track, Modifier.size(52.dp))
                    Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                        Text(track.title, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(track.artist, color = Color.Gray, maxLines = 1, fontSize = 13.sp)
                    }
                    TextButton({
                        favorites = if (track.id in favorites) favorites - track.id else favorites + track.id
                        prefs.edit().putStringSet("fav", favorites).apply()
                    }) { Text(if (track.id in favorites) "♥" else "♡", fontSize = 22.sp) }
                }
            }
        }
        if (player != null && tick >= 0) {
            val current = tracks.find { it.id == player.currentMediaItem?.mediaId }
            if (current != null) NowPlaying(current, player, tick)
        }
    }
}

@Composable
fun NowPlaying(track: Track, player: MediaController, tick: Int) {
    var drag by remember { mutableStateOf<Float?>(null) }
    val duration = player.duration.coerceAtLeast(1L).toFloat()
    val position = player.currentPosition.toFloat().coerceIn(0f, duration)
    Column(Modifier.fillMaxWidth().glass().padding(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Art(track, Modifier.size(64.dp))
            Column(Modifier.padding(start = 12.dp)) {
                Text(track.title, color = Color.White, maxLines = 1, fontWeight = FontWeight.Bold)
                Text(track.artist, color = Color.LightGray, maxLines = 1)
            }
        }
        Slider(drag ?: position, { drag = it }, valueRange = 0f..duration,
            onValueChangeFinished = { drag?.let { player.seekTo(it.toLong()) }; drag = null })
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton({ player.shuffleModeEnabled = !player.shuffleModeEnabled }) {
                Text(if (player.shuffleModeEnabled) "Shuffle ✓" else "Shuffle")
            }
            TextButton({ player.seekToPrevious() }) { Text("⏮", fontSize = 24.sp) }
            TextButton({ if (player.isPlaying) player.pause() else player.play() }) {
                Text(if (player.isPlaying) "⏸" else "▶", fontSize = 28.sp)
            }
            TextButton({ player.seekToNext() }) { Text("⏭", fontSize = 24.sp) }
            TextButton({ player.repeatMode = (player.repeatMode + 1) % 3 }) {
                Text(when (player.repeatMode) {
                    Player.REPEAT_MODE_ONE -> "One"
                    Player.REPEAT_MODE_ALL -> "All"
                    else -> "Repeat"
                })
            }
        }
    }
}
