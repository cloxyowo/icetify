package com.icetify

import org.json.JSONArray
import org.json.JSONObject
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import org.schabi.newpipe.extractor.services.youtube.linkHandler.YoutubeSearchQueryHandlerFactory
import org.schabi.newpipe.extractor.stream.DeliveryMethod
import org.schabi.newpipe.extractor.stream.StreamInfo
import org.schabi.newpipe.extractor.stream.StreamInfoItem
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.FutureTask

private const val AGENT = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0"

private object Http : Downloader() {
    override fun execute(request: Request): Response {
        val c = URL(request.url()).openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 15000
            c.readTimeout = 15000
            c.requestMethod = request.httpMethod()
            c.setRequestProperty("User-Agent", AGENT)
            request.headers().forEach { (name, values) ->
                c.setRequestProperty(name, null)
                values.forEach { c.addRequestProperty(name, it) }
            }
            request.dataToSend()?.let { data ->
                c.doOutput = true
                c.outputStream.use { it.write(data) }
            }
            val code = c.responseCode
            if (code == 429) throw ReCaptchaException("YouTube rate limit", request.url())
            val body = (if (code >= 400) c.errorStream else c.inputStream)?.bufferedReader()?.use { it.readText() }
            val headers = c.headerFields.filterKeys { it != null }
            return Response(code, c.responseMessage, headers, body, c.url.toString())
        } finally {
            c.disconnect()
        }
    }
}

object YouTube {
    private val cache = ConcurrentHashMap<String, Pair<String, Long>>()
    private val videoId = Regex("[A-Za-z0-9_-]{11}")

    init { NewPipe.init(Http) }

    /** Searches the Songs section of YouTube Music. Blocking. */
    fun search(query: String, badges: Boolean = true): List<Track> {
        // NewPipe doesn't report the explicit badge, so read it from YouTube Music alongside the search
        val explicit = FutureTask { if (badges) runCatching { explicitIds(query) }.getOrDefault(emptySet()) else emptySet() }
        Thread(explicit).start()
        val search = ServiceList.YouTube.getSearchExtractor(
            query, listOf(YoutubeSearchQueryHandlerFactory.MUSIC_SONGS), "")
        search.fetchPage()
        val marked = explicit.get()
        return search.initialPage.items.filterIsInstance<StreamInfoItem>()
            .map { toTrack(it, marked) }.distinctBy { it.id }
    }

    private fun toTrack(item: StreamInfoItem, marked: Set<String> = emptySet()): Track {
        val id = item.url.substringAfter("v=").substringBefore("&")
        val art = item.thumbnails.maxByOrNull { it.height }?.url.orEmpty()
            .replace(Regex("=w\\d+-h\\d+"), "=w544-h544")
            .ifEmpty { "https://i.ytimg.com/vi/$id/hqdefault.jpg" }
        return Track(id, item.name, item.uploaderName.orEmpty().removeSuffix(" - Topic"), art, id in marked)
    }

    /** Up to about 500 songs of a public or unlisted playlist. Blocking. */
    fun playlist(listId: String): Playlist {
        val list = ServiceList.YouTube.getPlaylistExtractor("https://www.youtube.com/playlist?list=$listId")
        list.fetchPage()
        var page = list.initialPage
        val tracks = page.items.map { toTrack(it) }.toMutableList()
        while (page.hasNextPage() && tracks.size < 500) {
            page = list.getPage(page.nextPage)
            tracks += page.items.map { toTrack(it) }
        }
        val cover = runCatching { list.thumbnails.maxByOrNull { it.height }?.url }.getOrNull().orEmpty()
        return Playlist(list.name, tracks, cover)
    }

    /** Video ids that YouTube Music marks as explicit. Blocking. */
    private fun explicitIds(query: String): Set<String> {
        val c = URL("https://music.youtube.com/youtubei/v1/search?prettyPrint=false").openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 5000
            c.readTimeout = 5000
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.setRequestProperty("Origin", "https://music.youtube.com")
            c.setRequestProperty("User-Agent", AGENT)
            val client = JSONObject().put("clientName", "WEB_REMIX").put("clientVersion", "1.20260101.01.00").put("hl", "en")
            val body = JSONObject().put("context", JSONObject().put("client", client))
                .put("query", query).put("params", "EgWKAQIIAWoMEA4QChADEAQQCRAF") // Songs only
            c.outputStream.use { it.write(body.toString().toByteArray()) }
            val ids = mutableSetOf<String>()
            fun walk(node: Any?) {
                if (node is JSONObject) {
                    val row = node.optJSONObject("musicResponsiveListItemRenderer")
                    if (row != null) {
                        val id = row.optJSONObject("playlistItemData")?.optString("videoId").orEmpty()
                        if (id.isNotEmpty() && "MUSIC_EXPLICIT_BADGE" in row.toString()) ids.add(id)
                    } else node.keys().forEach { walk(node.opt(it)) }
                } else if (node is JSONArray) (0 until node.length()).forEach { walk(node.opt(it)) }
            }
            walk(JSONObject(c.inputStream.bufferedReader().use { it.readText() }))
            return ids
        } finally {
            c.disconnect()
        }
    }

    /** Audio stream URL for a track. Blocking. */
    fun streamUrl(id: String, fallbackQuery: String): String {
        cache[id]?.let { (url, at) -> if (System.currentTimeMillis() - at < 3_600_000) return url }
        // Songs saved by the old provider have other ids: find them by name
        val video = if (videoId.matches(id)) id else search(fallbackQuery, false).first().id
        val info = StreamInfo.getInfo(ServiceList.YouTube, "https://www.youtube.com/watch?v=$video")
        val audio = info.audioStreams
            .filter { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }
            .maxByOrNull { it.averageBitrate }?.content
        val url = audio ?: info.videoStreams
            .first { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }.content
        cache[id] = url to System.currentTimeMillis()
        return url
    }

    private val castCache = ConcurrentHashMap<String, Pair<String, Long>>()

    /** TVs often can't play WebM, so casting asks for M4A. Blocking. */
    fun castUrl(id: String, fallbackQuery: String): String {
        castCache[id]?.let { (url, at) -> if (System.currentTimeMillis() - at < 3_600_000) return url }
        val video = if (videoId.matches(id)) id else search(fallbackQuery, false).first().id
        val url = StreamInfo.getInfo(ServiceList.YouTube, "https://www.youtube.com/watch?v=$video").audioStreams
            .filter { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP && it.format?.mimeType == "audio/mp4" }
            .maxBy { it.averageBitrate }.content
        castCache[id] = url to System.currentTimeMillis()
        return url
    }

    fun forget(id: String) { cache.remove(id); castCache.remove(id) }
}
