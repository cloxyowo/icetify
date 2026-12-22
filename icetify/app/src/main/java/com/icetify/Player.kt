package com.icetify

import android.os.SystemClock
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import coil3.compose.AsyncImage
import kotlinx.coroutines.delay

private fun time(ms: Float) = "%d:%02d".format((ms / 60000).toInt(), (ms / 1000).toInt() % 60)

@Composable
fun SeekBar(fraction: Float, onDrag: (Float) -> Unit, onDone: (Float) -> Unit) {
    val drag by rememberUpdatedState(onDrag)
    val done by rememberUpdatedState(onDone)
    BoxWithConstraints(Modifier.fillMaxWidth().height(32.dp)
        .pointerInput(Unit) { detectTapGestures { done((it.x / size.width).coerceIn(0f, 1f)) } }
        .pointerInput(Unit) {
            var x = 0f
            detectHorizontalDragGestures(
                onDragStart = { x = it.x },
                onDragEnd = { done((x / size.width).coerceIn(0f, 1f)) },
                onDragCancel = { done((x / size.width).coerceIn(0f, 1f)) }
            ) { change, amount ->
                change.consume()
                x += amount
                drag((x / size.width).coerceIn(0f, 1f))
            }
        }, contentAlignment = Alignment.CenterStart) {
        Box(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(Color(0x40FFFFFF)))
        Box(Modifier.fillMaxWidth(fraction).height(6.dp).clip(CircleShape).background(Color(0xFF9BD8FF)))
        Box(Modifier.offset(x = (maxWidth - 14.dp) * fraction).size(14.dp).clip(CircleShape).background(Color.White))
    }
}

@Composable
fun NowPlaying(track: Track, player: MediaController, tick: Int, heart: String, onHeart: () -> Unit, onClose: () -> Unit) {
    // Own clock, so the time keeps moving no matter what else redraws
    var now by remember { mutableLongStateOf(0L) }
    LaunchedEffect(Unit) { while (true) { now = SystemClock.elapsedRealtime(); delay(200) } }
    var drag by remember(track.id) { mutableStateOf<Float?>(null) }
    val appear = remember { Animatable(1f) }
    LaunchedEffect(Unit) { appear.animateTo(0f, spring(stiffness = Spring.StiffnessMediumLow)) }

    Box(Modifier.fillMaxSize().graphicsLayer { translationY = appear.value * size.height }.background(Backdrop)) {
        Crossfade(track.art, animationSpec = tween(600), label = "bg") {
            AsyncImage(it, null, Modifier.fillMaxSize().blur(70.dp).alpha(0.4f), contentScale = ContentScale.Crop)
        }
        LazyColumn(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            item {
                val tickNow = now
                val playing = tickNow >= 0 && player.isPlaying
                val duration = player.duration.coerceAtLeast(1L).toFloat()
                val position = drag?.let { it * duration } ?: player.currentPosition.toFloat().coerceIn(0f, duration)
                val buffering = player.playbackState == Player.STATE_BUFFERING
                val scale by animateFloatAsState(if (playing) 1f else 0.86f,
                    spring(dampingRatio = 0.6f, stiffness = Spring.StiffnessLow), label = "art")
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TextButton(onClose) { Text("⌄", fontSize = 30.sp) }
                    Crossfade(track.art, animationSpec = tween(500), label = "art") {
                        Art(it, Modifier.fillMaxWidth().aspectRatio(1f).graphicsLayer { scaleX = scale; scaleY = scale })
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(track.title, color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold,
                                maxLines = 1, modifier = Modifier.basicMarquee())
                            Text(track.artist, color = Color.LightGray, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        TextButton(onHeart) { Text(heart, fontSize = 30.sp) }
                    }
                    SeekBar(position / duration, { drag = it }, { player.seekTo((it * duration).toLong()); drag = null })
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text(time(position), color = Color.Gray, fontSize = 13.sp)
                        Text(time(duration), color = Color.Gray, fontSize = 13.sp)
                    }
                    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceEvenly) {
                        TextButton({ player.seekToPrevious() }) { Text("⏮\uFE0E", fontSize = 32.sp, color = Color.White) }
                        Box(Modifier.size(76.dp).clip(CircleShape).background(Color.White).clickable {
                            if (player.isPlaying) player.pause() else { player.prepare(); player.play() }
                        }, contentAlignment = Alignment.Center) {
                            if (buffering) CircularProgressIndicator(color = Color.Black)
                            else Text(if (playing) "⏸\uFE0E" else "▶\uFE0E", fontSize = 32.sp, color = Color.Black)
                        }
                        TextButton({ player.seekToNext() }) { Text("⏭\uFE0E", fontSize = 32.sp, color = Color.White) }
                    }
                    Row(Modifier.fillMaxWidth().glass().padding(4.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
                        TextButton({ player.shuffleModeEnabled = !player.shuffleModeEnabled }) {
                            Text(if (player.shuffleModeEnabled) "Shuffle ✓" else "Shuffle")
                        }
                        TextButton({ player.repeatMode = (player.repeatMode + 1) % 3 }) {
                            Text(when (player.repeatMode) {
                                Player.REPEAT_MODE_ONE -> "Repeat one"
                                Player.REPEAT_MODE_ALL -> "Repeat all"
                                else -> "Repeat off"
                            })
                        }
                    }
                    Text("Queue", color = Color.White, fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(top = 22.dp))
                }
            }
            items(player.mediaItemCount) { i ->
                if (i < player.mediaItemCount) {
                    TrackRow(player.getMediaItemAt(i).toTrack(), { player.seekTo(i, 0L); player.prepare(); player.play() }) {
                        TextButton({ player.removeMediaItem(i) }) { Text("✕") }
                    }
                }
            }
        }
    }
}
