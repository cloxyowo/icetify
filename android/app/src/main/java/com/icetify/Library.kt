package com.icetify

import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import org.json.JSONArray
import org.json.JSONObject

data class Track(val id: String, val title: String, val artist: String, val art: String,
                 val explicit: Boolean = false) {
    fun toMediaItem(): MediaItem {
        // Placeholder; PlaybackService swaps in the real stream URL just before loading
        val uri = Uri.Builder().scheme("icetify").authority("track").appendPath(id)
            .appendQueryParameter("q", "$title $artist").build()
        return MediaItem.Builder().setMediaId(id).setUri(uri)
            .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
            .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist)
                .setArtworkUri(if (art.isEmpty()) null else Uri.parse(art))
                .setExtras(Bundle().apply { putBoolean("explicit", explicit) }).build())
            .build()
    }
    fun toJson(): JSONObject = JSONObject().put("id", id).put("title", title).put("artist", artist).put("art", art)
        .put("explicit", explicit)
}

fun MediaItem.toTrack() = Track(mediaId, mediaMetadata.title?.toString() ?: "",
    mediaMetadata.artist?.toString() ?: "", mediaMetadata.artworkUri?.toString() ?: "",
    mediaMetadata.extras?.getBoolean("explicit") == true)

fun decode(text: String): List<Track> {
    val a = JSONArray(text)
    return (0 until a.length()).map { a.getJSONObject(it) }
        .map { Track(it.getString("id"), it.getString("title"), it.getString("artist"), it.getString("art"), it.optBoolean("explicit")) }
}

fun encode(list: List<Track>): String = JSONArray(list.map { it.toJson() }).toString()

