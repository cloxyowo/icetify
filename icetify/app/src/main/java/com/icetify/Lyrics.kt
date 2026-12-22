package com.icetify

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.*
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.abs

/** time is -1 for lyrics without timestamps. */
private data class Line(val time: Long, val text: String)

private val stamp = Regex("""\[(\d+):(\d+(?:\.\d+)?)]""")

private fun parse(lrc: String): List<Line> = lrc.lines().mapNotNull { row ->
    val m = stamp.find(row) ?: return@mapNotNull null
    val time = m.groupValues[1].toLong() * 60000 + (m.groupValues[2].toDouble() * 1000).toLong()
    Line(time, row.substring(m.range.last + 1).trim())
}

private fun request(query: String): JSONArray {
    val c = URL("https://lrclib.net/api/search?$query").openConnection() as HttpURLConnection
    c.connectTimeout = 10000
    c.readTimeout = 10000
    c.setRequestProperty("User-Agent", "Icetify (https://github.com/cloxyowo/icetify)")
    try {
        return JSONArray(c.inputStream.bufferedReader().readText())
    } finally {
        c.disconnect()
    }
}

/** Looks up LRCLIB, preferring synced lyrics whose length matches this recording. */
private fun findLyrics(track: Track, seconds: Long): List<Line> {
    val title = track.title.replace(Regex("""\s*[(\[].*?[)\]]"""), "").ifBlank { track.title }
    val artist = track.artist.removeSuffix(" - Topic")
    var found = request("track_name=${Uri.encode(title)}&artist_name=${Uri.encode(artist)}")
    if (found.length() == 0) found = request("q=${Uri.encode("$artist $title")}")
    val all = (0 until found.length()).map { found.getJSONObject(it) }
    fun gap(i: Int) = if (seconds > 0) abs(all[i].optDouble("duration", 0.0) - seconds) else 0.0
    val synced = all.indices.filter { !all[it].isNull("syncedLyrics") && gap(it) <= 8 }.minByOrNull { gap(it) }
    if (synced != null) return parse(all[synced].getString("syncedLyrics"))
    val plain = all.firstOrNull { !it.isNull("plainLyrics") } ?: return emptyList()
    return plain.getString("plainLyrics").lines().map { Line(-1, it) }
}

@Composable
fun LyricsScreen(track: Track, player: MediaController, playing: Boolean, onClose: () -> Unit) {
    var retry by remember { mutableIntStateOf(0) }
    // null = loading
    val result by produceState<Result<List<Line>>?>(null, track.id, retry) {
        value = null
        // The length is only known once the stream has loaded
        var waited = 0
        while (player.duration <= 0 && waited++ < 50) delay(100)
        val seconds = player.duration.coerceAtLeast(0) / 1000
        value = withContext(Dispatchers.IO) { runCatching { findLyrics(track, seconds) } }
    }
    val position by produceState(player.currentPosition, player) {
        while (true) { value = player.currentPosition; delay(40) }
    }
    BackHandler(onBack = onClose)
    val context = androidx.compose.ui.platform.LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", android.content.Context.MODE_PRIVATE) }
    var style by remember { mutableStateOf(prefs.getString("lyricStyle", "Glow")!!) }
    var offset by remember(track.id) { mutableLongStateOf(0L) }

    Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { } }) {
        Aurora(track.art)
        Box(Modifier.fillMaxSize().background(Color(0x66000000)))
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 24.dp)) {
            Row(Modifier.padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Art(track.art, Modifier.size(52.dp))
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(track.title, color = Color.White, fontWeight = FontWeight.Bold, maxLines = 1)
                    Text(track.artist, color = Dim, fontSize = 13.sp, maxLines = 1)
                }
                IconTap(Icons.Down, "Close lyrics", size = 30.dp, onClick = onClose)
            }
            Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                listOf("Glow", "Bounce", "Wave", "Rise", "Typewriter").forEach {
                    Pill(it, it == style) { style = it; prefs.edit().putString("lyricStyle", it).apply() }
                }
                Pill("Earlier") { offset += 500 }
                Pill("Later") { offset -= 500 }
                if (offset != 0L) Pill("Reset ${offset / 1000f}s") { offset = 0 }
            }
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                val lines = result?.getOrNull()
                when {
                    result == null -> CircularProgressIndicator(color = Ice)
                    lines == null -> Text("Couldn't load lyrics. Tap to retry.", color = Dim,
                        modifier = Modifier.press { retry++ }.padding(16.dp))
                    lines.isEmpty() -> Text("No lyrics for this one", color = Dim)
                    else -> key(track.id) { Lines(lines, position + offset, style) { player.seekTo((it - offset).coerceAtLeast(0)) } }
                }
            }
            Box(Modifier.fillMaxWidth().padding(12.dp), Alignment.Center) {
                Box(Modifier.size(64.dp).press { if (player.isPlaying) player.pause() else player.play() }
                    .clip(CircleShape).background(Color.White), Alignment.Center) {
                    androidx.compose.material3.Icon(if (playing) Icons.Pause else Icons.Play,
                        if (playing) "Pause" else "Play", Modifier.size(34.dp), Ink)
                }
            }
        }
    }
}

@Composable
private fun Lines(lines: List<Line>, position: Long, style: String, onSeek: (Long) -> Unit) {
    val synced = lines.firstOrNull()?.let { it.time >= 0 } == true
    val active = if (synced) lines.indexOfLast { it.time <= position + 150 } else -1
    val scroll = rememberLazyListState()
    val dragged by scroll.interactionSource.collectIsDraggedAsState()
    var browsing by remember { mutableStateOf(false) }
    // Let the listener scroll around, then glide back after a moment
    LaunchedEffect(dragged) {
        if (dragged) browsing = true else if (browsing) { delay(3000); browsing = false }
    }
    LaunchedEffect(active, browsing) {
        if (active < 0 || browsing) return@LaunchedEffect
        val item = scroll.layoutInfo.visibleItemsInfo.find { it.index == active }
        if (item == null) scroll.animateScrollToItem(active)
        else scroll.animateScrollBy(item.offset.toFloat(), tween(650, easing = FastOutSlowInEasing))
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize()
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithContent {
                drawContent()
                // Fade the top and bottom edges
                drawRect(Brush.verticalGradient(0f to Color.Transparent, 0.12f to Color.Black,
                    0.85f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
            }, scroll,
            contentPadding = PaddingValues(top = maxHeight * 0.25f, bottom = maxHeight * 0.65f)) {
            itemsIndexed(lines) { i, line ->
                val on = i == active
                val distance = if (active < 0) 1 else abs(i - active)
                val scale by animateFloatAsState(if (on) 1f else 0.86f, spring(0.55f, 220f), label = "scale")
                val alpha by animateFloatAsState(
                    if (!synced || on) 1f else (0.55f - distance * 0.07f).coerceAtLeast(0.22f),
                    tween(400), label = "alpha")
                val blur by animateDpAsState(
                    if (!synced || on || browsing) 0.dp else distance.coerceAtMost(4).dp,
                    tween(400), label = "blur")
                val end = lines.getOrNull(i + 1)?.time ?: (line.time + 5000)
                val fade = if (style == "Typewriter" && synced && i == active + 1 && line.text.isNotEmpty())
                    ((line.time - position - 150) / 600f).coerceIn(0f, 1f) else 1f
                Box(Modifier.fillMaxWidth()
                    .graphicsLayer {
                        scaleX = scale; scaleY = scale; this.alpha = alpha * fade
                        transformOrigin = TransformOrigin(0f, 0.5f)
                    }
                    .blur(blur, BlurredEdgeTreatment.Unbounded)
                    .pointerInput(line.time) { detectTapGestures { if (synced) onSeek(line.time) } }
                    .padding(vertical = 11.dp)) {
                    if (synced && line.text.isEmpty()) Dots(on, position, line.time, end)
                    else {
                        // Words light up one by one, paced by the line's length
                        val length = minOf(end - line.time, line.text.length * 90L + 500).coerceAtLeast(1)
                        val lit = if (on) (position + 150 - line.time).toFloat() / length * line.text.length
                            else 0f
                        val size = if (synced) 29.sp else 22.sp
                        if (on && style == "Typewriter") {
                            val n = lit.toInt().coerceIn(0, line.text.length)
                            Text(buildAnnotatedString {
                                append(line.text.take(n))
                                withStyle(SpanStyle(color = Color.Transparent)) { append(line.text.drop(n)) }
                            }, color = Color.White, fontSize = size, lineHeight = 36.sp, fontWeight = FontWeight.ExtraBold)
                        } else if (on && style != "Glow") MovingWords(line.text, lit, position, style)
                        else Text(buildAnnotatedString {
                            var start = 0
                            line.text.split(" ").forEach { word ->
                                val fill = ((lit - start) / word.length.coerceAtLeast(1)).coerceIn(0f, 1f)
                                val color = if (on) lerp(Color(0x55FFFFFF), Color.White, fill) else Color.White
                                val glow = if (on) Shadow(Ice.copy(alpha = fill * 0.8f), Offset.Zero, 24f)
                                    else Shadow(Color.Transparent)
                                withStyle(SpanStyle(color = color, shadow = glow)) { append("$word ") }
                                start += word.length + 1
                            }
                        }, fontSize = size, lineHeight = if (synced) 36.sp else 30.sp,
                            fontWeight = FontWeight.ExtraBold)
                    }
                }
            }
        }
    }
}

/** Instrumental break: three dots that fill up and breathe. */
@Composable
private fun Dots(on: Boolean, position: Long, start: Long, end: Long) {
    val breathe by rememberInfiniteTransition(label = "dots")
        .animateFloat(0.8f, 1.2f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "breathe")
    val done = if (on) (position - start).toFloat() / (end - start).coerceAtLeast(1) * 3 else 0f
    Row(Modifier.height(36.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        repeat(3) { i ->
            Box(Modifier.size(12.dp)
                .graphicsLayer { if (on) { scaleX = breathe; scaleY = breathe } }
                .background(Color.White.copy(alpha = 0.3f + 0.7f * (done - i).coerceIn(0f, 1f)), CircleShape))
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun MovingWords(text: String, lit: Float, position: Long, style: String) {
    FlowRow {
        var start = 0
        text.split(" ").forEachIndexed { i, word ->
            val fill = ((lit - start) / word.length.coerceAtLeast(1)).coerceIn(0f, 1f)
            start += word.length + 1
            Text("$word ", Modifier.graphicsLayer {
                val arc = kotlin.math.sin(fill * Math.PI).toFloat()
                when (style) {
                    "Bounce" -> { translationY = -arc * 12.dp.toPx(); scaleX = 1f + arc * 0.12f; scaleY = scaleX }
                    "Wave" -> translationY = kotlin.math.sin(position / 180.0 - i * 0.8).toFloat() * 4.dp.toPx()
                    "Rise" -> { translationY = (1f - fill) * 14.dp.toPx(); alpha = 0.15f + 0.85f * fill }
                }
            }, color = if (style == "Rise") Color.White else lerp(Color(0x55FFFFFF), Color.White, fill),
                fontSize = 29.sp, lineHeight = 36.sp, fontWeight = FontWeight.ExtraBold)
        }
    }
}
