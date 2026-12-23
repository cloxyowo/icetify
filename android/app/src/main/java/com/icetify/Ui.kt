package com.icetify

import android.content.Context
import android.os.Bundle
import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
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
import androidx.media3.session.SessionCommand
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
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
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (Offline.has(track.id)) Icon(Icons.Get, "Downloaded", Modifier.padding(end = 4.dp).size(14.dp), Ice)
                else if (Offline.waiting.firstOrNull()?.id == track.id)
                    Text("${Offline.progress}%", Modifier.padding(end = 6.dp), color = Ice, fontSize = 12.sp)
                else if (Offline.wanted(track.id)) Icon(Icons.Get, "Waiting to download", Modifier.padding(end = 4.dp).size(14.dp), Dim)
                Artist(track)
            }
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

/** Up to four covers in a square, with the name on a piece of glass. */
@Composable
private fun MixCard(mix: Mix, onClick: () -> Unit) {
    val covers = remember(mix) { mix.tracks.map { it.art }.filter { it.isNotEmpty() }.distinct().take(4) }
    val backdrop = rememberBackdrop()
    Box(Modifier.size(168.dp).press(onClick).clip(RoundedCornerShape(28.dp))) {
        Box(Modifier.fillMaxSize().source(backdrop)) {
            if (covers.size < 4) Art(covers.firstOrNull().orEmpty(), Modifier.fillMaxSize(), 0)
            else Column {
                covers.chunked(2).forEach { two ->
                    Row(Modifier.weight(1f)) { two.forEach { Art(it, Modifier.weight(1f).fillMaxHeight(), 0) } }
                }
            }
        }
        Column(Modifier.align(Alignment.BottomCenter).padding(8.dp).fillMaxWidth().glass(backdrop, 20.dp)
            .padding(horizontal = 14.dp, vertical = 9.dp)) {
            Text(mix.name, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(mix.note, color = Dim, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun Heading(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold)

private fun greeting() = when (java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY)) {
    in 5..11 -> "Good morning"
    in 12..17 -> "Good afternoon"
    in 18..22 -> "Good evening"
    else -> "Up late?"
}

/** In the order of [YouTube.chart]. */
private val genres = listOf("Trending", "Electronic", "Hip-Hop/Rap", "Pop", "Lo-Fi")

@Composable
fun Home(player: MediaController?) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    var favorites by remember { mutableStateOf(decode(prefs.getString("favs", "[]")!!)) }
    var recent by remember { mutableStateOf(decode(prefs.getString("recent", "[]")!!)) }
    var playlists by remember { mutableStateOf(decodePlaylists(prefs.getString("playlists", "[]")!!)) }
    val tabs = remember { listOf("Home" to Icons.Home, "Browse" to Icons.Compass, "Favorites" to Icons.Heart,
        "Recent" to Icons.Clock, "Playlists" to Icons.Lists) }
    var tab by remember { mutableIntStateOf(0) }
    var genre by remember { mutableStateOf("Trending") }
    var query by remember { mutableStateOf("") }
    var open by remember { mutableStateOf<String?>(null) }
    var openMix by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<Track?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    var importing by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    var settings by rememberSaveable { mutableStateOf(false) } // survives a trip to the file picker
    var order by remember { mutableStateOf<List<Track>?>(null) } // while a song is moved
    LaunchedEffect(Unit) { Updates.check(context) }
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

    val page = Taste.home
    val atHome = tab == 0 && query.isBlank()
    val mix = if (atHome) page.mixes.find { it.name == openMix } else null
    val scope = rememberCoroutineScope()
    LaunchedEffect(atHome, retry, current?.id) { if (atHome) scope.launch { Taste.refresh(context) } }
    // Nothing to go by yet, so the home page starts with what everyone plays
    val fresh = atHome && page.songs.isEmpty() && page.mixes.isEmpty()
    val browsing = query.isNotBlank() || tab == 1
    val asking = browsing || fresh && !Taste.making
    val chart = if (tab == 1) genres.indexOf(genre) else 0
    LaunchedEffect(asking, chart, query, retry) {
        if (!asking) return@LaunchedEffect
        online = emptyList(); loading = true; failed = false
        if (query.isNotBlank()) delay(400)
        val (term, spot) = query to chart
        val result = withContext(Dispatchers.IO) {
            runCatching {
                if (term.isNotBlank()) YouTube.search(term)
                else runCatching { YouTube.chart(spot) }.getOrElse {
                    android.util.Log.e("Icetify", "Chart failed", it)
                    YouTube.search(if (spot == 0) "top hits" else "${genres[spot]} hits")
                }
            }
        }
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
    val inPlaylists = !browsing && tab == 4
    val downloads = inPlaylists && open == Offline.LIST
    val own = inPlaylists && open != null && !downloads
    val shown = when {
        asking -> online
        atHome -> mix?.tracks ?: page.songs
        tab == 2 -> favorites
        tab == 3 -> recent
        downloads -> (Offline.songs + Offline.waiting).distinctBy { it.id }
        else -> order ?: playlists.find { it.name == open }?.tracks ?: emptyList()
    }
    fun play(start: Int, shuffle: Boolean) {
        player?.run {
            shuffleModeEnabled = shuffle
            setMediaItems(shown.map { it.toMediaItem() }, start, 0L)
            prepare(); play()
        }
    }

    /** A song that belongs to no list plays alone; the service adds songs someone might like after it. */
    fun pick(t: Track) {
        val alone = (browsing || fresh || tab == 3) && prefs.getBoolean("autoplay", true) && player?.repeatMode == Player.REPEAT_MODE_OFF
        if (!alone) return play(shown.indexOf(t), player?.shuffleModeEnabled == true)
        player?.run {
            if (currentMediaItem?.mediaId != t.id) { shuffleModeEnabled = false; setMediaItem(t.toMediaItem()) }
            else if (playbackState == Player.STATE_ENDED) seekTo(0L)
            prepare(); play()
        }
    }
    /** Never overwrites a playlist that has the same name. */
    fun keep(new: Playlist): String {
        val name = generateSequence(1) { it + 1 }.map { if (it == 1) new.name else "${new.name} ($it)" }
            .first { n -> playlists.none { it.name == n } }
        save(playlists + new.copy(name = name))
        return name
    }

    /** The song plays on if it is playing already; the service adds the ones that go with it. */
    fun radio(t: Track) {
        player?.run {
            shuffleModeEnabled = false
            if (currentMediaItem?.mediaId == t.id) {
                if (currentMediaItemIndex + 1 < mediaItemCount) removeMediaItems(currentMediaItemIndex + 1, mediaItemCount)
                if (currentMediaItemIndex > 0) removeMediaItems(0, currentMediaItemIndex)
            } else setMediaItem(t.toMediaItem())
            prepare(); play()
            sendCustomCommand(SessionCommand(RADIO, Bundle.EMPTY), Bundle().apply { putString("id", t.id) })
        }
        android.widget.Toast.makeText(context, "Finding songs you might like…", android.widget.Toast.LENGTH_SHORT).show()
    }

    val backdrop = rememberBackdrop()
    val density = LocalDensity.current
    var top by remember { mutableStateOf(0.dp) }
    var bottom by remember { mutableStateOf(0.dp) }
    val scroll = rememberLazyListState()
    LaunchedEffect(tab, genre, query, open, openMix) { scroll.scrollToItem(0) }
    val reorder = with(density) { rememberReorder(scroll, top.toPx(), bottom.toPx()) }
    reorder.keys = shown.map { it.id }
    reorder.move = { from, to -> if (own) order = shown.toMutableList().apply { add(to, removeAt(from)) } }
    fun dropped() {
        order?.let { new -> save(playlists.map { if (it.name == open) it.copy(tracks = new) else it }) }
        order = null
    }

    Box(Modifier.fillMaxSize()) {
        // Everything inside this box is what the glass refracts
        Box(Modifier.fillMaxSize().source(backdrop)) {
            Aurora(current?.art ?: "")
            LazyColumn(Modifier.fillMaxSize().safeDrawingPadding(), scroll,
                contentPadding = PaddingValues(12.dp, top + 4.dp, 12.dp, bottom + 8.dp)) {
                if (atHome && mix == null) item(key = "hello") {
                    Column(Modifier.padding(horizontal = 8.dp, vertical = 10.dp)) {
                        Text(greeting(), color = Color.White, fontSize = 28.sp, fontWeight = FontWeight.Black)
                        Text(if (fresh && !Taste.making) "Play and heart some songs, and this page gets to know you" else "Picked for you from what you play and love",
                            color = Dim, fontSize = 14.sp)
                    }
                }
                if (atHome && mix == null && page.mixes.isNotEmpty()) item(key = "mixes") {
                    Column {
                        Heading("Made for you", Modifier.padding(start = 8.dp, top = 6.dp, bottom = 10.dp))
                        LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp), contentPadding = PaddingValues(horizontal = 4.dp)) {
                            items(page.mixes, key = { it.name }) { m -> MixCard(m) { openMix = m.name } }
                        }
                    }
                }
                if (atHome && mix == null && shown.isNotEmpty()) item(key = "might") {
                    Row(Modifier.fillMaxWidth().padding(start = 8.dp, top = 18.dp, bottom = 6.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Heading(if (fresh) "Popular right now" else "You might like", Modifier.weight(1f))
                        Pill("Play all") { play(0, false) }
                    }
                }
                if (mix != null) item(key = "mix") {
                    Column(Modifier.padding(8.dp)) {
                        Text(mix.name, color = Color.White, fontSize = 28.sp, fontWeight = FontWeight.Black)
                        Text(mix.note, color = Dim, fontSize = 14.sp)
                        Row(Modifier.padding(top = 12.dp).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Pill("Back") { openMix = null }
                            Pill("Play", true) { if (shown.isNotEmpty()) play(0, false) }
                            Pill("Shuffle") { if (shown.isNotEmpty()) play(shown.indices.random(), true) }
                            Pill("Save as playlist") {
                                val name = keep(Playlist(mix.name, mix.tracks, ""))
                                android.widget.Toast.makeText(context, "Saved as $name", android.widget.Toast.LENGTH_SHORT).show()
                            }
                        }
                    }
                }
                if (inPlaylists && open == null) item(key = "import") {
                    Box(Modifier.padding(8.dp)) { Pill("Import playlist", true) { importing = true } }
                }
                if (inPlaylists && open == null && (Offline.songs.isNotEmpty() || Offline.waiting.isNotEmpty())) item(key = "downloads") {
                    Row(Modifier.fillMaxWidth().padding(vertical = 5.dp).press { open = Offline.LIST }
                        .clip(RoundedCornerShape(24.dp)).background(Color(0x1FFFFFFF)).padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(64.dp).clip(RoundedCornerShape(16.dp)).background(Color(0x33FFFFFF)), Alignment.Center) {
                            Icon(Icons.Get, null, Modifier.size(28.dp), Ice)
                        }
                        Column(Modifier.padding(start = 14.dp)) {
                            Text("Downloaded", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                            val left = Offline.waiting.size
                            Text("${Offline.songs.size} songs, ${remember(Offline.songs) { Offline.megabytes() }} MB" +
                                if (left > 0) ", $left to go" else "", color = Dim, fontSize = 13.sp)
                        }
                    }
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
                if ((inPlaylists && open != null) || (!browsing && (tab == 2 || tab == 3) && shown.isNotEmpty())) item(key = "actions") {
                    Row(Modifier.horizontalScroll(rememberScrollState()).padding(8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (inPlaylists) Pill("Back") { open = null }
                        Pill("Play", true) { if (shown.isNotEmpty()) play(0, false) }
                        Pill("Shuffle") { if (shown.isNotEmpty()) play(shown.indices.random(), true) }
                        if (!downloads && tab != 3 && shown.any { !Offline.has(it.id) && !Offline.wanted(it.id) })
                            Pill("Download") { Offline.add(shown) }
                        if (own) Pill("Rename") { renaming = true }
                        if (inPlaylists) Pill(if (downloads) "Remove all" else "Delete") { confirmDelete = true }
                    }
                }
                if (fresh && Taste.making || asking && loading) item(key = "loading") {
                    Box(Modifier.fillMaxWidth().padding(48.dp), Alignment.Center) { CircularProgressIndicator(color = Ice) }
                } else if (shown.isEmpty() && !(inPlaylists && open == null && playlists.isNotEmpty())) item(key = "empty") {
                    Column(Modifier.fillMaxWidth().padding(40.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(when {
                            asking && failed -> "Couldn't load songs. Check your connection."
                            asking -> "No songs found"
                            downloads -> "Tap the three dots on a song to download it"
                            inPlaylists -> "Tap the three dots on a song to add it to a playlist"
                            else -> "Songs you like and play show up here"
                        }, color = Dim)
                        if (asking && failed) Box(Modifier.padding(top = 12.dp)) { Pill("Try again", true) { retry++ } }
                    }
                }
                items(shown, key = { it.id }) { t ->
                    val on = t.id == current?.id
                    TrackRow(t, { pick(t) },
                        movable(reorder, t.id), on, on && playing) {
                        Heart(liked(t)) { toggle(t) }
                        IconTap(Icons.More, "More options", Dim, 20.dp) { menu = t }
                        if (own) Grip(reorder, t.id) { dropped() }
                    }
                }
            }
        }

        Column(Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(horizontal = 12.dp)
            .onSizeChanged { top = with(density) { it.height.toDp() } }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(if (festive) "Icetify 🎄" else "Icetify", Modifier
                    .clickable(interactionSource = null, indication = null) { taps++ }
                    .padding(start = 8.dp, top = 8.dp, bottom = 10.dp), color = Color.White,
                    fontSize = 32.sp, fontWeight = FontWeight.Black, letterSpacing = (-1).sp)
                Spacer(Modifier.weight(1f))
                Updates.newer?.let { (version, _) -> Pill("Get $version", true) { Updates.open(context) } }
                IconTap(Icons.Gear, "Settings", Dim) { settings = true }
            }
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
                    genres.forEach { g ->
                        Pill(g, g == genre) { genre = g }
                    }
                }
            }
        }

        Column(Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(12.dp)
            .onSizeChanged { bottom = with(density) { it.height.toDp() } + 24.dp }) {
            AnimatedVisibility(current != null, enter = slideInVertically { it } + fadeIn(), exit = fadeOut()) {
                if (current != null && player != null) Box(Modifier.glass(backdrop, 30.dp)) {
                    TrackRow(current, { full = true }) {
                        IconTap(if (playing) Icons.Pause else Icons.Play, if (playing) "Pause" else "Play", size = 28.dp) {
                            if (player.isPlaying) player.pause() else { player.prepare(); player.play() }
                        }
                        IconTap(Icons.Next, "Next song", size = 28.dp) { player.seekToNext() }
                    }
                }
            }
            TabBar(tabs, tab, backdrop) { tab = it; query = ""; open = null; openMix = null }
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
    BackHandler(mix != null) { openMix = null }
    BackHandler(full) { full = false }

    menu?.let { t ->
        SongMenu(t, playlists, { menu = null },
            onPlayNext = { player?.run { addMediaItem(if (mediaItemCount == 0) 0 else currentMediaItemIndex + 1, t.toMediaItem()) } },
            onQueue = { player?.addMediaItem(t.toMediaItem()) },
            onRadio = { radio(t) },
            onDislike = {
                Taste.dislike(t)
                player?.run {
                    for (i in mediaItemCount - 1 downTo currentMediaItemIndex + 1) if (getMediaItemAt(i).mediaId == t.id) removeMediaItem(i)
                    if (currentMediaItem?.mediaId == t.id && hasNextMediaItem()) seekToNextMediaItem()
                }
                android.widget.Toast.makeText(context, "You won't get this one again", android.widget.Toast.LENGTH_SHORT).show()
            },
            onArtist = { query = t.artist },
            onRemove = if (!own) null else ({
                save(playlists.map { p -> if (p.name == open) p.copy(tracks = p.tracks.filter { it.id != t.id }) else p })
            }),
            onAdd = { name ->
                val old = playlists.find { it.name == name }
                val new = Playlist(name, ((old?.tracks ?: emptyList()) + t).distinctBy { it.id }, old?.art.orEmpty())
                save(if (old == null) playlists + new else playlists.map { if (it.name == name) new else it })
            })
    }
    if (importing) ImportDialog({ importing = false }) { new -> keep(new) }
    if (renaming) RenameDialog(open.orEmpty(), { name -> playlists.any { it.name == name } }, { renaming = false }) { new ->
        Widgets.rename(context, open.orEmpty(), new)
        save(playlists.map { if (it.name == open) it.copy(name = new) else it })
        open = new
    }
    if (settings) SettingsSheet(favorites, playlists, onRestore = { merged ->
        favorites = merged.favorites
        prefs.edit().putString("favs", encode(favorites)).apply()
        save(merged.playlists)
    }) { settings = false }
    if (confirmDelete) AlertDialog({ confirmDelete = false },
        title = { Text(if (downloads) "Remove all downloads?" else "Delete $open?") },
        confirmButton = {
            TextButton({
                if (downloads) Offline.remove(Offline.songs + Offline.waiting) else save(playlists.filter { it.name != open })
                open = null; confirmDelete = false
            }) { Text(if (downloads) "Remove" else "Delete") }
        },
        dismissButton = { TextButton({ confirmDelete = false }) { Text("Cancel") } })
}
