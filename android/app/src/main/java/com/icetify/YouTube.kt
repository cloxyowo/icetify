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
import kotlin.math.pow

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
            if ("/player?" in request.url() && body != null) YouTube.measure(body)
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

    /** YouTube Music's own lists for the genres on the Browse page: the US charts, dance, hip-hop, pop and lo-fi. Blocking. */
    fun chart(genre: Int): List<Track> {
        val list = listOf("PL4fGSI1pDJn6O1LS0XSdF3RyO0Rq_LDeI", "RDCLAK5uy_kHuLGBRAcZKzBFZVa_JWqHcLC-zk1FAeU",
            "RDCLAK5uy_kw2wIlEv9llILhO0qoMTLsBBhmjzuibAc", "RDCLAK5uy_lvsJjhLzHoBcMJgsjxa-_5_uBys41yJ74",
            "RDCLAK5uy_nZJzoZEBYRptA2XXskbxGTvKkevapT_F4")[genre]
        return songs(music("browse", JSONObject().put("browseId", "VL$list"))).ifEmpty { error("Empty list") }
    }

    /** Songs that go well with this one, the way YouTube Music picks them for its radio. Blocking. */
    fun radio(track: Track): List<Track> {
        // Only songs from YouTube Music have a radio worth hearing. Videos and Spotify songs are looked up there first.
        val seed = if (videoId.matches(track.id) && "googleusercontent.com" in track.art) track.id
            else search("${track.title} ${track.artist}", false).first().id
        fun others(list: List<Track>) = list.filter { it.id != seed && it.id != track.id }
        val body = JSONObject().put("videoId", seed).put("playlistId", "RDAMVM$seed").put("isAudioOnly", true)
        // YouTube refuses radios on some connections. What it finds for the artist is the next best thing.
        return runCatching { others(songs(music("next", body))) }.getOrDefault(emptyList())
            .ifEmpty { others(search(track.artist)) }
    }

    private fun words(node: JSONObject?): String {
        val runs = node?.optJSONArray("runs") ?: return ""
        return (0 until runs.length()).joinToString("") { runs.optJSONObject(it)?.optString("text").orEmpty() }
    }

    private fun cover(thumbnail: JSONObject?): String {
        val sizes = thumbnail?.optJSONArray("thumbnails") ?: return ""
        return sizes.optJSONObject(sizes.length() - 1)?.optString("url").orEmpty().replace(Regex("=w\\d+-h\\d+"), "=w544-h544")
    }

    /** All songs in an answer of YouTube Music. */
    private fun songs(answer: JSONObject): List<Track> {
        val found = LinkedHashMap<String, Track>()
        fun add(id: String, title: String, by: String, art: String, explicit: Boolean) {
            if (id.isNotEmpty() && title.isNotEmpty() && id !in found)
                found[id] = Track(id, title, by.substringBefore(" • "), art.ifEmpty { "https://i.ytimg.com/vi/$id/hqdefault.jpg" }, explicit)
        }
        fun walk(node: Any?) {
            if (node is JSONArray) for (i in 0 until node.length()) walk(node.opt(i))
            if (node !is JSONObject) return
            val pair = node.optJSONObject("playlistPanelVideoWrapperRenderer")
            val next = node.optJSONObject("playlistPanelVideoRenderer")
            val row = node.optJSONObject("musicResponsiveListItemRenderer")
            if (pair != null) walk(pair.optJSONObject("primaryRenderer")) // the song; its video is the other half
            else if (next != null) add(next.optString("videoId"), words(next.optJSONObject("title")), words(next.optJSONObject("longBylineText")),
                cover(next.optJSONObject("thumbnail")), "MUSIC_EXPLICIT_BADGE" in next.optString("badges"))
            else if (row != null) {
                fun column(i: Int) = words(row.optJSONArray("flexColumns")?.optJSONObject(i)
                    ?.optJSONObject("musicResponsiveListItemFlexColumnRenderer")?.optJSONObject("text"))
                add(row.optJSONObject("playlistItemData")?.optString("videoId").orEmpty(), column(0), column(1),
                    cover(row.optJSONObject("thumbnail")?.optJSONObject("musicThumbnailRenderer")?.optJSONObject("thumbnail")),
                    "MUSIC_EXPLICIT_BADGE" in row.toString())
            } else node.keys().forEach { walk(node.opt(it)) }
        }
        walk(answer)
        return found.values.toList()
    }

    /** Video ids that YouTube Music marks as explicit. Blocking. */
    private fun explicitIds(query: String): Set<String> =
        songs(music("search", JSONObject().put("query", query).put("params", "EgWKAQIIAWoMEA4QChADEAQQCRAF"))) // Songs only
            .filter { it.explicit }.map { it.id }.toSet()

    /** Asks YouTube Music. Blocking. */
    private fun music(path: String, body: JSONObject): JSONObject {
        val c = URL("https://music.youtube.com/youtubei/v1/$path?prettyPrint=false").openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 8000
            c.readTimeout = 8000
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.setRequestProperty("Origin", "https://music.youtube.com")
            c.setRequestProperty("User-Agent", AGENT)
            val client = JSONObject().put("clientName", "WEB_REMIX").put("clientVersion", "1.20260101.01.00").put("hl", "en")
            body.put("context", JSONObject().put("client", client))
            c.outputStream.use { it.write(body.toString().toByteArray()) }
            return JSONObject(c.inputStream.bufferedReader().use { it.readText() })
        } finally {
            c.disconnect()
        }
    }

    // How much louder than usual songs are, in decibels, as YouTube measured it. By video, and by track.
    private val measured = ConcurrentHashMap<String, Float>()
    private val loud = ConcurrentHashMap<String, Float>()
    private val details = Regex("\"videoDetails\"\\s*:\\s*\\{\\s*\"videoId\"\\s*:\\s*\"([A-Za-z0-9_-]{11})\"")
    private val decibels = Regex("\"loudnessDb\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)")

    /** NewPipe doesn't report the loudness, so it is read from the answers that pass by. */
    internal fun measure(answer: String) {
        val video = details.find(answer)?.groupValues?.get(1) ?: return
        measured[video] = decibels.find(answer)?.groupValues?.get(1)?.toFloatOrNull() ?: return
    }

    /** Known once the stream was looked up. */
    fun loudness(id: String): Float? = loud[id]
    fun remember(id: String, decibels: Float) { loud[id] = decibels }

    /** What the volume is multiplied with, so loud songs are no louder than the others. */
    fun gain(decibels: Float?): Float = 10f.pow(-(decibels ?: 0f).coerceIn(0f, 15f) / 20f)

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
        measured[video]?.let { loud[id] = it }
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
