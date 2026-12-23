package com.icetify

import android.content.Context
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.FutureTask
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.ln1p
import kotlin.math.pow
import kotlin.math.sign

data class Mix(val name: String, val note: String, val tracks: List<Track>)
/** What the home page shows, and when it was made. */
data class HomePage(val made: Long = 0L, val mixes: List<Mix> = emptyList(), val songs: List<Track> = emptyList())

/**
 * Learns what someone likes from what they play, skip and heart, and picks songs from it. All of that stays on the phone.
 * The same as taste.rs on Windows, where its tests are.
 */
object Taste {
    /** How often a song was played to the end, how often it was skipped, and when last. Old plays slowly fade. */
    private class Heard(val track: Track, var plays: Double, var skips: Double, var at: Long)

    private const val MOST = 600
    private const val FRESH = 6 * 3_600_000L
    private const val FADE = 60 * 86_400_000.0
    private val heard = ArrayList<Heard>()
    private var app: Context? = null
    private var running = false
    private var again = 0L

    /** Whether the first look at the home page is still being worked on. */
    var making by mutableStateOf(true)
        private set
    /** Only changed on the main thread. */
    var home by mutableStateOf(HomePage())
        private set

    private fun prefs(context: Context) = context.getSharedPreferences("icetify", Context.MODE_PRIVATE)
    private fun fade(n: Double, since: Long) = n * 0.5.pow(since.coerceAtLeast(0L) / FADE)

    @Synchronized
    fun init(context: Context) {
        if (app != null) return
        app = context.applicationContext
        runCatching {
            val all = JSONArray(prefs(context).getString("heard", "[]")!!)
            for (i in 0 until all.length()) all.getJSONObject(i).let { o ->
                heard += Heard(decode(JSONArray().put(o.getJSONObject("track")).toString())[0], o.optDouble("plays", 0.0), o.optDouble("skips", 0.0), o.optLong("at"))
            }
        }
        runCatching {
            val o = JSONObject(prefs(context).getString("home", "{}")!!)
            val mixes = o.getJSONArray("mixes")
            home = HomePage(o.getLong("made"), List(mixes.length()) { mixes.getJSONObject(it) }.map {
                Mix(it.getString("name"), it.getString("note"), decode(it.getJSONArray("tracks").toString())) }, decode(o.getJSONArray("songs").toString()))
        }
    }

    private fun saveHeard() {
        val all = JSONArray(heard.map { JSONObject().put("track", it.track.toJson()).put("plays", it.plays).put("skips", it.skips).put("at", it.at) })
        app?.let { prefs(it).edit().putString("heard", all.toString()).apply() }
    }
    private fun show(page: HomePage) {
        home = page
        val mixes = JSONArray(page.mixes.map { JSONObject().put("name", it.name).put("note", it.note).put("tracks", JSONArray(encode(it.tracks))) })
        val text = JSONObject().put("made", page.made).put("mixes", mixes).put("songs", JSONArray(encode(page.songs))).toString()
        app?.let { prefs(it).edit().putString("home", text).apply() }
    }

    /** The same song often exists several times, with "(feat. …)" or "[Official Video]" behind its name. */
    fun key(t: Track): String {
        val title = t.title.lowercase()
        val end = (1 until title.length).firstOrNull { title[it] == '(' || title[it] == '[' } ?: title.length
        return title.substring(0, end).trim() + "|" + artists(t.artist).firstOrNull().orEmpty()
    }
    /** Everyone who plays on a song, in small letters. */
    private fun artists(names: String) = names.lowercase().replace(" feat. ", ",").replace(" & ", ",").replace(" x ", ",")
        .split(',').map { it.trim() }.filter { it.isNotEmpty() }
    /** The name that stands first, unless the whole of it is one band like "Earth, Wind & Fire". */
    private fun lead(names: String, all: Set<String>): String {
        val end = listOf(names.indexOf(" & "), names.indexOf(", ")).filter { it >= 0 }.minOrNull() ?: names.length
        val first = names.substring(0, end)
        return if (first in all || names.count { it == ',' || it == '&' } > 2) first else names
    }

    private fun entry(t: Track, now: Long): Heard {
        val k = key(t)
        val i = heard.indexOfFirst { key(it.track) == k }
        val h = if (i >= 0) heard.removeAt(i) else Heard(t, 0.0, 0.0, now)
        h.plays = fade(h.plays, now - h.at)
        h.skips = fade(h.skips, now - h.at)
        h.at = now
        heard.add(0, h)
        while (heard.size > MOST) heard.removeAt(heard.size - 1)
        return h
    }
    /** Someone moved on after this much of a song. */
    @Synchronized
    fun listened(t: Track, at: Long, long: Long) {
        val part = if (long > 0) at.toDouble() / long else 0.0
        val now = System.currentTimeMillis()
        if (part >= 0.5 || at >= 120_000) entry(t, now).plays += 1.0
        else if (at < 30_000 && part < 0.3) entry(t, now).skips += 1.0
        else return
        saveHeard()
    }
    /** "Not for me": the song is never picked again. */
    @Synchronized
    fun dislike(t: Track) {
        entry(t, System.currentTimeMillis()).run { plays = 0.0; skips = 1000.0 }
        saveHeard()
        val k = key(t)
        fun without(list: List<Track>) = list.filter { key(it) != k }
        show(home.copy(mixes = home.mixes.map { it.copy(tracks = without(it.tracks)) }, songs = without(home.songs)))
    }

    /** Puts a new home page together when the old one had its time. */
    suspend fun refresh(context: Context) {
        if (running) return
        val now = System.currentTimeMillis()
        if (now < again || home.songs.isNotEmpty() && now - home.made in 0 until FRESH) { making = false; return }
        running = true
        making = true
        try {
            val page = withContext(Dispatchers.IO) { runCatching { build(likes(context), now) }.onFailure { Log.e("Icetify", "Home failed", it) }.getOrNull() }
            if (page == null) again = now + 60_000 else if (page.songs.isNotEmpty()) show(page)
        } finally {
            running = false
            making = false
        }
    }

    /** What plays after a song that belongs to no list: songs that go with it, the ones someone likes first. Blocking. */
    fun follow(context: Context, seed: Track): List<Track> = likes(context).follow(seed, YouTube.radio(seed), home.songs)

    @Synchronized
    private fun likes(context: Context): Likes {
        val saved = prefs(context)
        fun list(name: String) = runCatching { decode(saved.getString(name, "[]")!!) }.getOrDefault(emptyList())
        val playlists = runCatching { decodePlaylists(saved.getString("playlists", "[]")!!) }.getOrDefault(emptyList())
        val likes = Likes()
        list("favs").forEachIndexed { i, t -> likes.add(t, 3.0 + 1.0 / (1.0 + i / 5.0)) } // new ones come first
        for (p in playlists) for (t in p.tracks) likes.add(t, 1.0)
        val recent = list("recent")
        for (t in recent) likes.add(t, 0.3)
        val now = System.currentTimeMillis()
        for (h in heard) likes.add(h.track, minOf(fade(h.plays, now - h.at), 8.0) - 1.5 * fade(h.skips, now - h.at))
        likes.lately = recent.take(20).map { key(it) }.toSet()
        likes.plays = heard.map { it.track to fade(it.plays - it.skips, now - it.at) }.filter { it.second > 1.4 }.sortedByDescending { it.second }.map { it.first }
        likes.settle()
        return likes
    }

    /** How much someone likes songs and artists, from everything the app knows. Below zero is dislike. */
    private class Likes {
        val songs = LinkedHashMap<String, Pair<Track, Double>>()
        val artists = HashMap<String, Double>()
        var lately = emptySet<String>()
        var plays = emptyList<Track>()
        private var top = 1.0

        fun add(t: Track, by: Double) {
            val k = key(t)
            val old = songs[k]
            songs[k] = (old?.first ?: t) to (old?.second ?: 0.0) + by
            artists(t.artist).forEachIndexed { i, a -> artists[a] = (artists[a] ?: 0.0) + if (i == 0) by else by / 2 }
        }
        fun settle() {
            for ((a, v) in artists.entries.map { it.key to it.value }) artists[a] = sign(v) * ln1p(abs(v))
            top = maxOf(1.0, artists.values.maxOrNull() ?: 1.0)
        }
        /** From about -1 to 1. */
        private fun artist(t: Track) = (artists(t.artist).map { artists[it] ?: 0.0 }.maxByOrNull { abs(it) } ?: 0.0) / top

        /** The best liked songs, each by someone else. `turn` changes the order a little, so every day is different. */
        fun seeds(n: Int, turn: Long) = songs.values.filter { it.second > 0 }
            .sortedByDescending { (t, v) -> ln1p(v) + artist(t) + luck(t.id, turn) * 1.2 }
            .map { it.first }.distinctBy { artists(it.artist).firstOrNull() }.take(n)

        /** The best of the candidates, best first, without the same artist all the time. Songs that were skipped a lot never come. */
        fun best(from: List<Pair<Track, Double>>, n: Int): List<Track> {
            class Choice(val track: Track, val worth: Double, val by: List<String>)
            val left = from.filter { (t, _) -> (songs[key(t)]?.second ?: 0.0) > -1.0 }.distinctBy { key(it.first) }.distinctBy { it.first.id }
                .mapTo(ArrayList()) { (t, v) -> Choice(t, v + 0.5 * artist(t) - if (key(t) in lately) 0.6 else 0.0, artists(t.artist)) }
            val out = ArrayList<Choice>()
            while (out.size < n && left.isNotEmpty()) {
                val near = out.takeLast(4)
                val next = left.maxByOrNull { c -> c.worth - near.count { o -> o.by.any { it in c.by } } * 0.35 }!!
                left.remove(next)
                out += next
            }
            return out.map { it.track }
        }
        fun follow(seed: Track, similar: List<Track>, home: List<Track>): List<Track> {
            if (similar.isEmpty()) return emptyList()
            val near = similar.flatMap { artists(it.artist) }.toSet()
            // Without a real radio, on some connections, all similar songs are by the same few people
            val few = near.size < 6
            val all = similar.mapIndexed { i, t -> t to 1.0 - i.toDouble() / similar.size } +
                home.map { t -> t to if (artists(t.artist).any { it in near }) 0.6 else if (few) 0.45 else -0.2 }
            return best(all.filter { key(it.first) != key(seed) }, 25)
        }
    }

    /** A number from 0 to 1 that is always the same for a song on one day. */
    private fun luck(id: String, turn: Long): Double {
        var h = -3750763034362895579L xor turn * -7046029254386353131L
        for (c in id) h = (h xor c.code.toLong()) * 1099511628211L
        return ((h xor (h ushr 29)) * -4658895280553007687L ushr 40) / (1 shl 24).toDouble()
    }

    /** Nothing when there is no connection, an empty page when there is nothing to go by yet. Blocking. */
    private fun build(likes: Likes, now: Long): HomePage? {
        val turn = now / FRESH
        val seeds = likes.seeds(6, turn)
        if (seeds.isEmpty()) return HomePage(now)
        val found = seeds.map { t -> t to FutureTask { runCatching { YouTube.radio(t) }.getOrDefault(emptyList()) }.also { thread { it.run() } } }
            .map { (t, songs) -> t to songs.get() }.filter { it.second.isNotEmpty() }
        if (found.isEmpty()) return null
        // Songs that go well with several favorites count more
        val all = LinkedHashMap<String, Pair<Track, Double>>()
        for ((_, list) in found) list.forEachIndexed { i, t ->
            val old = all[key(t)] ?: (t to luck(t.id, turn) * 0.3)
            all[key(t)] = old.first to old.second + 0.5 - 0.4 * i / list.size
        }
        val new = all.filterKeys { it !in likes.songs }.values.toList()
        val songs = likes.best(new, 20)
        val shown = songs.map { key(it) }.toSet()
        val mixes = ArrayList<Mix>()

        val loved = likes.songs.values.filter { it.second >= 1.0 }.map { (t, v) -> t to ln1p(v) / 3 + luck(t.id, turn) }
        if (loved.size >= 4) {
            val a = likes.best(loved, 15)
            val b = likes.best(new.filter { key(it.first) !in shown }, 15)
            val both = (0 until maxOf(a.size, b.size)).flatMap { listOfNotNull(a.getOrNull(it), b.getOrNull(it)) }
            mixes += Mix("Your mix", "What you love, and what goes with it", both.distinctBy { it.id })
        }
        val names = (found.flatMap { it.second } + likes.songs.values.map { it.first }).map { it.artist }.toSet()
        for ((seed, list) in found.take(4)) {
            val who = lead(seed.artist, names)
            val rest = likes.best(list.mapIndexed { i, t -> t to 1.0 - 0.7 * i / list.size + luck(t.id, turn) * 0.2 }.filter { key(it.first) != key(seed) }, 24)
            val tracks = (listOf(seed) + rest).distinctBy { it.id }
            val others = tracks.filter { who.lowercase() !in artists(it.artist) }.map { lead(it.artist, names) }.filter { it.isNotEmpty() && it != who }.distinct()
            val note = when (others.size) { 0 -> "Songs that go with it"; 1 -> "With ${others[0]}"; else -> "With ${others[0]} and ${others[1]}" }
            if (tracks.size >= 6 && who.isNotEmpty()) mixes += Mix("$who mix", note, tracks)
        }
        if (likes.plays.size >= 5) mixes.add(minOf(1, mixes.size), Mix("On repeat", "What you play the most", likes.plays.take(30).distinctBy { it.id }))
        val strange = likes.best(new.filter { (t, _) -> artists(t.artist).none { it in likes.artists } }, 25)
        if (strange.size >= 8) mixes += Mix("New to you", "Artists you haven't played here yet", strange)
        return HomePage(now, mixes.distinctBy { it.name }, songs)
    }
}
