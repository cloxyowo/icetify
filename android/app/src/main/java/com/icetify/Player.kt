package com.icetify

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private fun time(ms: Float) = "%d:%02d".format((ms / 60000).toInt(), (ms / 1000).toInt() % 60)

@Composable
fun SeekBar(fraction: Float, active: Boolean, onDrag: (Float) -> Unit, onDone: (Float) -> Unit) {
    val drag by rememberUpdatedState(onDrag)
    val done by rememberUpdatedState(onDone)
    val height by animateDpAsState(if (active) 14.dp else 7.dp, spring(0.5f), label = "seek")
    Box(Modifier.fillMaxWidth().height(32.dp)
        .pointerInput(Unit) { detectTapGestures { done((it.x / size.width).coerceIn(0f, 1f)) } }
        .pointerInput(Unit) {
            var x = 0f
            fun value() = (x / size.width).coerceIn(0f, 1f)
            detectHorizontalDragGestures(
                onDragStart = { x = it.x; drag(value()) },
                onDragEnd = { done(value()) },
                onDragCancel = { done(value()) }
            ) { change, amount -> change.consume(); x += amount; drag(value()) }
        }, Alignment.CenterStart) {
        Box(Modifier.fillMaxWidth().height(height).clip(CircleShape).background(Color(0x40FFFFFF))) {
            Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).fillMaxHeight().background(Color.White))
        }
    }
}

/** Seek bar and transport buttons, shared by the player and the lyrics screen. */
@Composable
fun PlayerControls(player: MediaController, track: Track, version: Int, compact: Boolean = false) {
    val position by produceState(player.currentPosition, player) {
        while (true) { value = player.currentPosition; delay(200) }
    }
    var drag by remember(track.id) { mutableStateOf<Float?>(null) }
    val playing = remember(version) { player.isPlaying }
    val buffering = remember(version) { player.playbackState == Player.STATE_BUFFERING }
    val shuffle = remember(version) { player.shuffleModeEnabled }
    val repeat = remember(version) { player.repeatMode }
    val duration = player.duration.coerceAtLeast(1L).toFloat()
    val shownAt = drag?.let { it * duration } ?: position.toFloat().coerceIn(0f, duration)
    val main = if (compact) 64.dp else 76.dp
    val skip = if (compact) 34.dp else 38.dp

    Column {
        SeekBar(shownAt / duration, drag != null, { drag = it },
            { player.seekTo((it * duration).toLong()); drag = null })
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text(time(shownAt), color = Dim, fontSize = 12.sp)
            Text(time(duration), color = Dim, fontSize = 12.sp)
        }
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            IconTap(Icons.Shuffle, if (shuffle) "Shuffle on" else "Shuffle off",
                if (shuffle) Ice else Dim) { player.shuffleModeEnabled = !shuffle }
            IconTap(Icons.Prev, "Previous song", size = skip) { player.seekToPrevious() }
            Box(Modifier.size(main).press {
                if (player.isPlaying) player.pause() else { player.prepare(); player.play() }
            }.clip(CircleShape).background(Color.White), Alignment.Center) {
                if (buffering) CircularProgressIndicator(color = Ink)
                else AnimatedContent(playing, transitionSpec = {
                    scaleIn(spring(0.5f)) + fadeIn() togetherWith scaleOut() + fadeOut()
                }, label = "playpause") {
                    Icon(if (it) Icons.Pause else Icons.Play, if (it) "Pause" else "Play",
                        Modifier.size(main / 2), Ink)
                }
            }
            IconTap(Icons.Next, "Next song", size = skip) { player.seekToNext() }
            Box(contentAlignment = Alignment.BottomCenter) {
                IconTap(Icons.Repeat, "Repeat", if (repeat == Player.REPEAT_MODE_OFF) Dim else Ice) {
                    player.repeatMode = (repeat + 1) % 3
                }
                if (repeat == Player.REPEAT_MODE_ONE) Text("1", color = Ice, fontSize = 10.sp)
            }
        }
    }
}

@Composable
fun NowPlaying(track: Track, player: MediaController, version: Int, liked: Boolean,
               onHeart: () -> Unit, onClose: () -> Unit) {
    val position by produceState(player.currentPosition, player) {
        while (true) { value = player.currentPosition; delay(200) }
    }
    val playing = remember(version) { player.isPlaying }
    val index = remember(version) { player.currentMediaItemIndex }
    val queue = remember(version) { List(player.mediaItemCount) { player.getMediaItemAt(it).toTrack() } }
    val scale by animateFloatAsState(if (playing) 1f else 0.84f, spring(0.55f, Spring.StiffnessLow), label = "art")
    val swipe = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val backdrop = rememberBackdrop()
    var lyrics by remember { mutableStateOf(false) }
    var casting by remember { mutableStateOf(false) }
    if (casting) CastDialog { casting = false }
    var discord by remember { mutableStateOf(false) }
    if (discord) DiscordDialog { discord = false }
    var equalizer by remember { mutableStateOf(false) }
    if (equalizer) EqualizerSheet { equalizer = false }

    // A song can be in the queue twice, so the rows are numbered
    val rows = remember(queue) {
        val seen = HashMap<String, Int>()
        queue.map { t -> val n = (seen[t.id] ?: 0) + 1; seen[t.id] = n; "${t.id}#$n" to t }
    }
    // While a row is moved, until the player has caught up
    var order by remember(rows) { mutableStateOf<List<Pair<String, Track>>?>(null) }
    val list = rememberLazyListState()
    val reorder = rememberReorder(list, 40f, 40f)
    reorder.keys = (order ?: rows).map { it.first }
    reorder.move = { from, to -> order = (order ?: rows).toMutableList().apply { add(to, removeAt(from)) } }
    fun dropped(key: String) {
        val from = rows.indexOfFirst { it.first == key }
        val to = order?.indexOfFirst { it.first == key } ?: from
        if (from >= 0 && to >= 0 && from != to) player.moveMediaItem(from, to) else order = null
    }

    Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { } }) {
        Aurora(track.art, Modifier.source(backdrop))
        LazyColumn(Modifier.fillMaxSize().safeDrawingPadding(), list,
            contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            item {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    // Pull down on the handle to close
                    Box(Modifier.fillMaxWidth().height(48.dp).pointerInput(Unit) {
                        var pulled = 0f
                        detectVerticalDragGestures(onDragStart = { pulled = 0f },
                            onDragEnd = { if (pulled > 80.dp.toPx()) onClose() }) { c, dy -> c.consume(); pulled += dy }
                    }, Alignment.Center) { IconTap(Icons.Down, "Close player", size = 30.dp, onClick = onClose) }

                    // Swipe the artwork to skip
                    Box(Modifier.fillMaxWidth().aspectRatio(1f).pointerInput(Unit) {
                        fun settle() { scope.launch { swipe.animateTo(0f, spring(0.65f)) } }
                        detectHorizontalDragGestures(
                            onDragEnd = {
                                if (swipe.value < -size.width / 4) player.seekToNext()
                                else if (swipe.value > size.width / 4) player.seekToPreviousMediaItem()
                                settle()
                            },
                            onDragCancel = { settle() }
                        ) { c, dx -> c.consume(); scope.launch { swipe.snapTo(swipe.value + dx) } }
                    }.graphicsLayer {
                        scaleX = scale; scaleY = scale
                        translationX = swipe.value; rotationZ = swipe.value / 80f
                    }) {
                        AnimatedContent(track.art, transitionSpec = {
                            (fadeIn(tween(350)) + scaleIn(initialScale = 0.9f)) togetherWith fadeOut(tween(250))
                        }, label = "cover") {
                            Art(it, Modifier.fillMaxSize().shadow(30.dp, androidx.compose.foundation.shape.RoundedCornerShape(32.dp)), 32)
                        }
                    }

                    Column(Modifier.padding(top = 20.dp).fillMaxWidth().glass(backdrop, 34.dp, dark = false).padding(18.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(track.title, color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold,
                                    maxLines = 1, modifier = Modifier.basicMarquee())
                                Artist(track, 16.sp)
                            }
                            Box(Modifier.padding(horizontal = 8.dp).press { lyrics = true }.clip(CircleShape)
                                .background(Color(0x30FFFFFF)).padding(horizontal = 14.dp, vertical = 8.dp)) {
                                Text("Lyrics", color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                            }
                            Heart(liked, 30.dp, onHeart)
                        }
                        PlayerControls(player, track, version)
                    }
                    Row(Modifier.fillMaxWidth().padding(8.dp, 24.dp, 8.dp, 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text("Queue", Modifier.weight(1f), color = Color.White, fontWeight = FontWeight.Bold, fontSize = 18.sp)
                        Pill(Cast.device?.name?.take(12) ?: "Cast", Cast.device != null) { casting = true }
                        Spacer(Modifier.width(8.dp))
                        // position ticks, so the minutes left stay fresh
                        val left = position.let { if (sleepAt == 0L) 0L else (sleepAt - android.os.SystemClock.elapsedRealtime() + 59_999) / 60_000 }
                        Pill(if (left > 0) "Sleep in $left min" else "Sleep timer", left > 0) {
                            val next = listOf(15L, 30L, 45L, 60L).firstOrNull { it > left }
                            sleepAt = if (next == null) 0L else android.os.SystemClock.elapsedRealtime() + next * 60_000
                        }
                    }
                }
            }
            item {
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
                    Pill("Equalizer", Sound.on) { equalizer = true }
                    Pill("Discord status") { discord = true }
                }
            }
            items(order ?: rows, key = { it.first }) { (key, t) ->
                val i = rows.indexOfFirst { it.first == key }
                TrackRow(t, { player.seekTo(i, 0L); player.prepare(); player.play() },
                    movable(reorder, key), i == index, i == index && playing) {
                    IconTap(Icons.Close, "Remove from queue", Dim, 18.dp) { player.removeMediaItem(i) }
                    Grip(reorder, key) { dropped(key) }
                }
            }
        }
        AnimatedVisibility(lyrics, enter = slideInVertically(spring(0.85f, 300f)) { it } + fadeIn(),
            exit = slideOutVertically(tween(280)) { it } + fadeOut()) {
            LyricsScreen(track, player, version, liked, onHeart) { lyrics = false }
        }
    }
}
