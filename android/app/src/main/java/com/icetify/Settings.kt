package com.icetify

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/** Favorites and playlists as a file the Windows app reads too. */
fun backup(favorites: List<Track>, playlists: List<Playlist>): String = JSONObject().put("icetify", 1)
    .put("favorites", JSONArray(encode(favorites))).put("playlists", JSONArray(encodePlaylists(playlists))).toString(2)

class Merged(val favorites: List<Track>, val playlists: List<Playlist>, val songs: Int, val lists: Int)

/** Adds what is missing from such a file and removes nothing. Null for some other file. */
fun merge(file: String, favorites: List<Track>, playlists: List<Playlist>): Merged? {
    val all = runCatching { JSONObject(file.removePrefix("\uFEFF")) }.getOrNull() ?: return null
    if (all.optJSONArray("favorites") == null && all.optJSONArray("playlists") == null) return null
    fun objects(a: JSONArray?) = if (a == null) emptyList<JSONObject>() else (0 until a.length()).mapNotNull { a.optJSONObject(it) }
    fun tracks(a: JSONArray?) = objects(a).filter { it.optString("id").isNotEmpty() }.map {
        Track(it.optString("id"), it.optString("title"), it.optString("artist"), it.optString("art"), it.optBoolean("explicit"))
    }
    var songs = 0
    var lists = 0
    fun add(old: List<Track>, new: List<Track>) = (old + new).distinctBy { it.id }.also { songs += maxOf(0, it.size - old.size) }
    val liked = add(favorites, tracks(all.optJSONArray("favorites")))
    val result = playlists.toMutableList()
    for (p in objects(all.optJSONArray("playlists"))) {
        val name = p.optString("name").trim()
        if (name.isEmpty()) continue
        var i = result.indexOfFirst { it.name == name }
        if (i < 0) { result += Playlist(name, emptyList(), p.optString("art")); i = result.lastIndex; lists++ }
        result[i] = result[i].copy(tracks = add(result[i].tracks, tracks(p.optJSONArray("tracks"))))
    }
    return Merged(liked, result, songs, lists)
}

/** Looks for a newer Icetify on GitHub. */
object Updates {
    // The number stays the same when the project or its owner is renamed
    private const val LATEST = "https://api.github.com/repositories/1507950844/releases/latest"

    /** Version and page of a newer release. */
    var newer by mutableStateOf<Pair<String, String>?>(null)
        private set
    private var asked = false

    fun version(context: Context): String =
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()

    private fun parts(version: String): List<Int>? = version.split('.').map { it.toIntOrNull() }
        .let { all -> all.filterNotNull().takeIf { it.size == all.size } }

    private fun isNewer(a: String, b: String): Boolean {
        val x = parts(a) ?: return false
        val y = parts(b) ?: return false
        for (i in 0 until maxOf(x.size, y.size)) {
            val d = (x.getOrNull(i) ?: 0) - (y.getOrNull(i) ?: 0)
            if (d != 0) return d > 0
        }
        return false
    }

    suspend fun check(context: Context) {
        if (asked) return
        asked = true
        val found = withContext(Dispatchers.IO) {
            runCatching {
                val c = URL(LATEST).openConnection() as HttpURLConnection
                try {
                    c.connectTimeout = 10000
                    c.readTimeout = 10000
                    c.setRequestProperty("User-Agent", "Icetify")
                    val latest = JSONObject(c.inputStream.bufferedReader().use { it.readText() })
                    latest.getString("tag_name").removePrefix("v") to latest.getString("html_url")
                } finally {
                    c.disconnect()
                }
            }.getOrNull()
        } ?: return
        if (found.second.startsWith("https://github.com/") && isNewer(found.first, version(context))) newer = found
    }

    fun open(context: Context) {
        val page = newer?.second ?: return
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page))) }
            .onFailure { Toast.makeText(context, "No browser found", Toast.LENGTH_SHORT).show() }
    }
}

/** A line with a switch. */
@Composable
fun Switched(label: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().toggleable(on, role = Role.Switch, onValueChange = onChange).padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        Switch(on, null)
    }
}

@Composable
private fun Line(label: String, value: String = "", onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().press(onClick).padding(vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        if (value.isNotEmpty()) Text(value, color = Dim, fontSize = 14.sp)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsSheet(favorites: List<Track>, playlists: List<Playlist>, onRestore: (Merged) -> Unit, onClose: () -> Unit) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    val scope = rememberCoroutineScope()
    var autoplay by remember { mutableStateOf(prefs.getBoolean("autoplay", true)) }
    var even by remember { mutableStateOf(prefs.getBoolean("even", true)) }
    var equalizer by remember { mutableStateOf(false) }
    var discord by remember { mutableStateOf(false) }
    fun say(text: String) = Toast.makeText(context, text, Toast.LENGTH_LONG).show()

    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) scope.launch {
            val text = backup(favorites, playlists)
            val saved = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(text.toByteArray()) } }
            }
            say(if (saved.isSuccess) "Backup saved" else "Couldn't save the backup")
        }
    }
    val restore = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            val merged = withContext(Dispatchers.IO) {
                runCatching {
                    val text = context.contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText() }
                    merge(text, favorites, playlists)
                }.getOrNull()
            }
            when {
                merged == null -> say("That file is not an Icetify backup")
                merged.songs == 0 && merged.lists == 0 -> say("Everything in that backup is already here")
                else -> {
                    onRestore(merged)
                    val songs = if (merged.songs == 1) "1 song" else "${merged.songs} songs"
                    val lists = if (merged.lists == 1) "1 playlist" else "${merged.lists} playlists"
                    say(if (merged.lists == 0) "Added $songs" else "Added $songs and $lists")
                }
            }
        }
    }

    ModalBottomSheet(onDismissRequest = onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Color(0xF2141A2C)) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 28.dp)) {
            Text("Settings", Modifier.padding(bottom = 10.dp), color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold)
            Switched("Keep playing songs I might like", autoplay) { autoplay = it; prefs.edit().putBoolean("autoplay", it).apply() }
            Switched("Even out the volume", even) { even = it; prefs.edit().putBoolean("even", it).apply() }
            Line("Equalizer", Sound.name) { equalizer = true }
            Line("Discord status") { discord = true }
            Line("Save a backup") { runCatching { save.launch("Icetify backup.json") }.onFailure { say("No app for files found") } }
            Line("Restore a backup") { runCatching { restore.launch(arrayOf("*/*")) }.onFailure { say("No app for files found") } }
            Updates.newer?.let { (version, _) ->
                Box(Modifier.padding(vertical = 10.dp)) { Pill("Get Icetify $version", true) { Updates.open(context) } }
            }
            Text("Icetify ${remember { Updates.version(context) }}", Modifier.padding(top = 8.dp), color = Dim, fontSize = 13.sp)
        }
    }
    if (equalizer) EqualizerSheet { equalizer = false }
    if (discord) DiscordDialog { discord = false }
}

@Composable
fun RenameDialog(old: String, taken: (String) -> Boolean, onClose: () -> Unit, onRename: (String) -> Unit) {
    var name by remember { mutableStateOf(old) }
    val new = name.trim()
    val clash = new != old && taken(new)
    AlertDialog(onClose,
        title = { Text("Rename playlist") },
        text = {
            OutlinedTextField(name, { name = it }, singleLine = true, isError = clash, label = { Text("Name") },
                supportingText = { if (clash) Text("You already have a playlist with that name") })
        },
        confirmButton = {
            TextButton({ if (new != old) onRename(new); onClose() }, enabled = new.isNotEmpty() && !clash) { Text("Rename") }
        },
        dismissButton = { TextButton(onClose) { Text("Cancel") } })
}
