package com.icetify

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.text.TextStyle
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

@Composable
fun Art(url: String, modifier: Modifier, corner: Int = 16) {
    Box(modifier.clip(RoundedCornerShape(corner.dp))
        .background(Brush.linearGradient(listOf(Color(0xFF4FA8E8), Color(0xFF7B5CE0))))) {
        AsyncImage(url.ifEmpty { null }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    }
}

/** Artist name, led by an "E" tag for explicit songs. */
@Composable
fun Artist(track: Track, size: TextUnit = 13.sp) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (track.explicit) Box(Modifier.padding(end = 6.dp).size(15.dp).clip(RoundedCornerShape(3.dp))
            .background(Color(0xFFB3B8C4)).clearAndSetSemantics { contentDescription = "Explicit" }, Alignment.Center) {
            Text("E", color = Ink, fontSize = 10.sp, lineHeight = 10.sp, fontWeight = FontWeight.Bold)
        }
        Text(track.artist, color = Dim, maxLines = 1, fontSize = size, overflow = TextOverflow.Ellipsis)
    }
}

/** Three bouncing bars over the artwork of the loaded track. */
@Composable
private fun Equalizer(playing: Boolean) {
    val t = rememberInfiniteTransition(label = "eq")
    val bars = listOf(420, 300, 520).map {
        t.animateFloat(0.25f, 1f, infiniteRepeatable(tween(it), RepeatMode.Reverse), label = "bar")
    }
    Box(Modifier.size(54.dp).clip(RoundedCornerShape(16.dp)).background(Color(0x80000000)).drawBehind {
        val w = 4.dp.toPx()
        bars.forEachIndexed { i, v ->
            val h = 24.dp.toPx() * if (playing) v.value else 0.25f
            drawRoundRect(Ice, Offset(size.width / 2 - w * 2.5f + i * w * 2, size.height * 0.72f - h),
                Size(w, h), CornerRadius(w / 2))
        }
    })
}

@Composable
fun TrackRow(track: Track, onClick: () -> Unit, modifier: Modifier = Modifier, active: Boolean = false,
             playing: Boolean = false, actions: @Composable RowScope.() -> Unit) {
    val fill by animateColorAsState(if (active) Color(0x24FFFFFF) else Color.Transparent, label = "row")
    Row(modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(fill)
        .clickable(onClick = onClick).padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box {
            Art(track.art, Modifier.size(54.dp))
            if (active) Equalizer(playing)
        }
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(track.title, color = if (active) Ice else Color.White, maxLines = 1,
                overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold)
            Artist(track)
        }
        actions()
    }
}

@Composable
fun Pill(text: String, on: Boolean = false, onClick: () -> Unit) {
    val fill by animateColorAsState(if (on) Ice else Color(0x22FFFFFF), label = "pill")
    Box(Modifier.press(onClick).clip(CircleShape).background(fill).padding(horizontal = 16.dp, vertical = 9.dp)) {
        Text(text, color = if (on) Ink else Color.White, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

/** Bottom tabs with a liquid drop that stretches as it travels. */
@Composable
private fun TabBar(names: List<String>, selected: Int, backdrop: Backdrop, onPick: (Int) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().glass(backdrop, 32.dp).padding(6.dp).height(48.dp)) {
        val w = maxWidth / names.size
        val left by animateDpAsState(w * selected, spring(0.7f, 350f), label = "left")
        val right by animateDpAsState(w * (selected + 1), spring(0.7f, 600f), label = "right")
        Box(Modifier.offset(x = minOf(left, right)).width((right - left).coerceAtLeast(w / 2)).fillMaxHeight()
            .clip(CircleShape).background(Color(0x38FFFFFF)).border(1.dp, Color(0x55FFFFFF), CircleShape))
        Row {
            names.forEachIndexed { i, name ->
                Box(Modifier.width(w).fillMaxHeight().press { onPick(i) }, Alignment.Center) {
                    Text(name, color = if (i == selected) Color.White else Dim, fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold, maxLines = 1)
                }
            }
        }
    }
}

@Composable
fun Home(player: MediaController?) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    var favorites by remember { mutableStateOf(decode(prefs.getString("favs", "[]")!!)) }
    var recent by remember { mutableStateOf(decode(prefs.getString("recent", "[]")!!)) }
    var playlists by remember { mutableStateOf(decodePlaylists(prefs.getString("playlists", "[]")!!)) }
    val tabs = listOf("Browse", "Favorites", "Recent", "Playlists")
    var tab by remember { mutableIntStateOf(0) }
    var genre by remember { mutableStateOf("Trending") }
    var query by remember { mutableStateOf("") }
    var open by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<Track?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    var importing by remember { mutableStateOf(false) }
    var online by remember { mutableStateOf(emptyList<Track>()) }
    var loading by remember { mutableStateOf(true) }
    var failed by remember { mutableStateOf(false) }
    var retry by remember { mutableIntStateOf(0) }
    var full by remember { mutableStateOf(false) }
    remember { festive = prefs.getBoolean("festive", false) }
    var taps by remember { mutableIntStateOf(0) }
    LaunchedEffect(taps) {
        if (taps >= 3) {
            festive = !festive
            prefs.edit().putBoolean("festive", festive).apply()
            android.widget.Toast.makeText(context, if (festive) "Merry Christmas! 🎄" else "Christmas mode off",
                android.widget.Toast.LENGTH_SHORT).show()
            taps = 0
        } else if (taps > 0) { delay(500); taps = 0 }
    }

    // Redraw on player events instead of polling
    var version by remember { mutableIntStateOf(0) }
    DisposableEffect(player) {
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) { version++ }
        }
        player?.addListener(listener)
        version++
        onDispose { player?.removeListener(listener) }
    }
    val current = remember(version, player) { player?.currentMediaItem?.toTrack() }
    val playing = remember(version, player) { player?.isPlaying == true }

    fun save(list: List<Playlist>) {
        playlists = list
        prefs.edit().putString("playlists", encodePlaylists(list)).apply()
        Widgets.refreshLists(context)
    }
    fun toggle(t: Track) {
        favorites = if (favorites.any { it.id == t.id }) favorites.filter { it.id != t.id } else listOf(t) + favorites
        prefs.edit().putString("favs", encode(favorites)).apply()
        Widgets.refreshLists(context)
    }
    fun liked(t: Track) = favorites.any { it.id == t.id }

    // Playlists imported before covers were fetched get them now
    LaunchedEffect(Unit) {
        val missing = (playlists.flatMap { it.tracks } + favorites + recent)
            .filter { it.art.isEmpty() && it.id.startsWith("spotify:track:") }.distinctBy { it.id }
        if (missing.isEmpty()) return@LaunchedEffect
        val found = withContext(Dispatchers.IO) { withCovers(missing) }.associate { it.id to it.art }
        fun fill(list: List<Track>) = list.map { if (it.art.isEmpty()) it.copy(art = found[it.id].orEmpty()) else it }
        favorites = fill(favorites)
        recent = fill(recent)
        prefs.edit().putString("favs", encode(favorites)).putString("recent", encode(recent)).apply()
        save(playlists.map { it.copy(tracks = fill(it.tracks)) })
    }

    val browsing = query.isNotBlank() || tab == 0
    LaunchedEffect(browsing, genre, query, retry) {
        if (!browsing) return@LaunchedEffect
        online = emptyList(); loading = true; failed = false
        if (query.isNotBlank()) delay(400)
        val term = when {
            query.isNotBlank() -> query
            genre == "Trending" -> "top hits"
            else -> "$genre hits"
        }
        val result = withContext(Dispatchers.IO) { runCatching { YouTube.search(term) } }
        result.onFailure { android.util.Log.e("Icetify", "Search failed", it) }
        online = result.getOrDefault(emptyList())
        failed = result.isFailure
        loading = false
    }
    LaunchedEffect(current?.id) {
        if (current != null) {
            recent = (listOf(current) + recent.filter { it.id != current.id }).take(30)
            prefs.edit().putString("recent", encode(recent)).apply()
        }
    }
    val inPlaylists = !browsing && tab == 3
    val shown = when {
        browsing -> online
        tab == 1 -> favorites
        tab == 2 -> recent
        else -> playlists.find { it.name == open }?.tracks ?: emptyList()
    }
    fun play(start: Int, shuffle: Boolean) {
        player?.run {
            shuffleModeEnabled = shuffle
            setMediaItems(shown.map { it.toMediaItem() }, start, 0L)
            prepare(); play()
        }
    }

    val backdrop = rememberBackdrop()
    val density = LocalDensity.current
    var top by remember { mutableStateOf(0.dp) }
    var bottom by remember { mutableStateOf(0.dp) }
    val scroll = rememberLazyListState()
    LaunchedEffect(tab, genre, query, open) { scroll.scrollToItem(0) }

    Box(Modifier.fillMaxSize()) {
        // Everything inside this box is what the glass refracts
        Box(Modifier.fillMaxSize().source(backdrop)) {
            Aurora(current?.art ?: "")
            LazyColumn(Modifier.fillMaxSize().safeDrawingPadding(), scroll,
                contentPadding = PaddingValues(12.dp, top + 4.dp, 12.dp, bottom + 8.dp)) {
                if (inPlaylists && open == null) item(key = "import") {
                    Box(Modifier.padding(8.dp)) { Pill("Import playlist", true) { importing = true } }
                }
                if (inPlaylists && open == null) items(playlists, key = { "p:" + it.name }) { pl ->
                    Row(Modifier.animateItem().fillMaxWidth().padding(vertical = 5.dp).press { open = pl.name }
                        .clip(RoundedCornerShape(24.dp)).background(Color(0x1FFFFFFF)).padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Art(pl.cover, Modifier.size(64.dp))
                        Column(Modifier.padding(start = 14.dp)) {
                            Text(pl.name, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                            Text("${pl.tracks.size} songs", color = Dim, fontSize = 13.sp)
                        }
                    }
                }
                if ((inPlaylists && open != null) || (!browsing && (tab == 1 || tab == 2) && shown.isNotEmpty())) item(key = "actions") {
                    Row(Modifier.padding(8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (inPlaylists) Pill("Back") { open = null }
                        Pill("Play", true) { if (shown.isNotEmpty()) play(0, false) }
                        Pill("Shuffle") { if (shown.isNotEmpty()) play(shown.indices.random(), true) }
                        if (inPlaylists) Pill("Delete") { confirmDelete = true }
                    }
                }
                if (browsing && loading) item(key = "loading") {
                    Box(Modifier.fillMaxWidth().padding(48.dp), Alignment.Center) { CircularProgressIndicator(color = Ice) }
                } else if (shown.isEmpty() && !(inPlaylists && open == null && playlists.isNotEmpty())) item(key = "empty") {
                    Column(Modifier.fillMaxWidth().padding(40.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(when {
                            browsing && failed -> "Couldn't load songs. Check your connection."
                            browsing -> "No songs found"
                            inPlaylists -> "Tap the three dots on a song to add it to a playlist"
                            else -> "Songs you like and play show up here"
                        }, color = Dim)
                        if (browsing && failed) Box(Modifier.padding(top = 12.dp)) { Pill("Try again", true) { retry++ } }
                    }
                }
                items(shown, key = { it.id }) { t ->
                    val on = t.id == current?.id
                    TrackRow(t, { play(shown.indexOf(t), player?.shuffleModeEnabled == true) },
                        Modifier.animateItem(), on, on && playing) {
                        Heart(liked(t)) { toggle(t) }
                        IconTap(Icons.More, "More options", Dim, 20.dp) { menu = t }
                        if (inPlaylists) IconTap(Icons.Close, "Remove from playlist", Dim, 18.dp) {
                            save(playlists.map { p -> if (p.name == open) p.copy(tracks = p.tracks.filter { it.id != t.id }) else p })
                        }
                    }
                }
            }
        }

        Column(Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(horizontal = 12.dp)
            .onSizeChanged { top = with(density) { it.height.toDp() } }) {
            Text(if (festive) "Icetify 🎄" else "Icetify", Modifier
                .clickable(interactionSource = null, indication = null) { taps++ }
                .padding(start = 8.dp, top = 8.dp, bottom = 10.dp), color = Color.White,
                fontSize = 32.sp, fontWeight = FontWeight.Black, letterSpacing = (-1).sp)
            Row(Modifier.fillMaxWidth().glass(backdrop).height(54.dp).padding(start = 20.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                BasicTextField(query, { query = it }, Modifier.weight(1f), singleLine = true,
                    textStyle = TextStyle(Color.White, 16.sp), cursorBrush = SolidColor(Ice),
                    decorationBox = { field -> Box { if (query.isEmpty()) Text("Search songs", color = Dim); field() } })
                if (query.isNotEmpty()) IconTap(Icons.Close, "Clear search", Dim, 18.dp) { query = "" }
            }
            AnimatedVisibility(browsing && query.isBlank()) {
                Row(Modifier.padding(top = 10.dp).horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf("Trending", "Electronic", "Hip-Hop/Rap", "Pop", "Lo-Fi").forEach { g ->
                        Pill(g, g == genre) { genre = g }
                    }
                }
            }
        }

        Column(Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(12.dp)
            .onSizeChanged { bottom = with(density) { it.height.toDp() } + 24.dp }) {
            AnimatedVisibility(current != null, enter = slideInVertically { it } + fadeIn(), exit = fadeOut()) {
                if (current != null && player != null) Box(Modifier.padding(bottom = 8.dp).glass(backdrop, 30.dp)) {
                    TrackRow(current, { full = true }) {
                        IconTap(if (playing) Icons.Pause else Icons.Play, if (playing) "Pause" else "Play", size = 28.dp) {
                            if (player.isPlaying) player.pause() else { player.prepare(); player.play() }
                        }
                        IconTap(Icons.Next, "Next song", size = 28.dp) { player.seekToNext() }
                    }
                }
            }
            TabBar(tabs, tab, backdrop) { tab = it; query = ""; open = null }
        }

        AnimatedVisibility(full && current != null,
            enter = slideInVertically(spring(0.85f, 300f)) { it } + fadeIn(),
            exit = slideOutVertically(tween(280)) { it } + fadeOut()) {
            val track = current
            if (track != null && player != null) NowPlaying(track, player, version, liked(track),
                { toggle(track) }, { full = false })
        }
        if (festive) Snow()
    }
    BackHandler(inPlaylists && open != null) { open = null }
    BackHandler(full) { full = false }

    menu?.let { t ->
        SongMenu(t, playlists, { menu = null },
            onPlayNext = { player?.run { addMediaItem(if (mediaItemCount == 0) 0 else currentMediaItemIndex + 1, t.toMediaItem()) } },
            onQueue = { player?.addMediaItem(t.toMediaItem()) },
            onArtist = { query = t.artist },
            onAdd = { name ->
                val old = playlists.find { it.name == name }
                val new = Playlist(name, ((old?.tracks ?: emptyList()) + t).distinctBy { it.id }, old?.art.orEmpty())
                save(if (old == null) playlists + new else playlists.map { if (it.name == name) new else it })
            })
    }
    if (importing) ImportDialog({ importing = false }) { new ->
        // Never overwrite a playlist that has the same name
        val name = generateSequence(1) { it + 1 }.map { if (it == 1) new.name else "${new.name} ($it)" }
            .first { n -> playlists.none { it.name == n } }
        save(playlists + new.copy(name = name))
    }
    if (confirmDelete) AlertDialog({ confirmDelete = false },
        title = { Text("Delete $open?") },
        confirmButton = { TextButton({ save(playlists.filter { it.name != open }); open = null; confirmDelete = false }) { Text("Delete") } },
        dismissButton = { TextButton({ confirmDelete = false }) { Text("Cancel") } })
}
