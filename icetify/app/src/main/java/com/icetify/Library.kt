package com.icetify

import android.content.ContentUris
import android.content.Context
import android.net.Uri
import android.provider.MediaStore.Audio.Media
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata

data class Track(val id: String, val title: String, val artist: String, val album: String, val uri: Uri) {
    fun toMediaItem(): MediaItem = MediaItem.Builder()
        .setMediaId(id)
        .setUri(uri)
        .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
        .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(album).build())
        .build()
}

fun scan(context: Context): List<Track> {
    val out = mutableListOf<Track>()
    val cols = arrayOf(Media._ID, Media.TITLE, Media.ARTIST, Media.ALBUM)
    context.contentResolver.query(
        Media.EXTERNAL_CONTENT_URI, cols, "${Media.IS_MUSIC} != 0", null, "${Media.TITLE} COLLATE NOCASE"
    )?.use { c ->
        while (c.moveToNext()) {
            val id = c.getLong(0)
            out += Track(
                id.toString(), c.getString(1) ?: "Unknown", c.getString(2) ?: "Unknown artist",
                c.getString(3) ?: "", ContentUris.withAppendedId(Media.EXTERNAL_CONTENT_URI, id)
            )
        }
    }
    return out
}
