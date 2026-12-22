package com.icetify

import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

const val API = "https://api.audius.co/v1"

data class Track(val id: String, val title: String, val artist: String, val art: String) {
    fun toMediaItem(): MediaItem {
        val uri = Uri.parse("$API/tracks/$id/stream?app_name=ICETIFY")
        return MediaItem.Builder().setMediaId(id).setUri(uri)
            .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
            .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist)
                .setArtworkUri(if (art.isEmpty()) null else Uri.parse(art)).build())
            .build()
    }
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("artist", artist).put("art", art)
}

fun MediaItem.toTrack() = Track(mediaId, mediaMetadata.title?.toString() ?: "",
    mediaMetadata.artist?.toString() ?: "", mediaMetadata.artworkUri?.toString() ?: "")

fun decode(text: String): List<Track> {
    val a = JSONArray(text)
    return (0 until a.length()).map { a.getJSONObject(it) }
        .map { Track(it.getString("id"), it.getString("title"), it.getString("artist"), it.getString("art")) }
}

fun encode(list: List<Track>): String = JSONArray(list.map { it.toJson() }).toString()

fun fetch(path: String): List<Track> {
    val c = URL("$API/$path&app_name=ICETIFY").openConnection() as HttpURLConnection
    c.connectTimeout = 15000
    c.readTimeout = 15000
    try {
        val a = JSONObject(c.inputStream.bufferedReader().readText()).getJSONArray("data")
        return (0 until a.length()).map { a.getJSONObject(it) }
            .filter { it.optBoolean("is_streamable", true) }
            .map {
                Track(it.getString("id"), it.optString("title"),
                    it.optJSONObject("user")?.optString("name") ?: "",
                    it.optJSONObject("artwork")?.optString("480x480") ?: "")
            }.distinctBy { it.id }
    } finally {
        c.disconnect()
    }
}
