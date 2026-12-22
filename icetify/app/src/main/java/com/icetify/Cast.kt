package com.icetify

import android.text.TextUtils.htmlEncode
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper
import java.net.*
import kotlin.concurrent.thread

private const val AVT = "urn:schemas-upnp-org:service:AVTransport:1"

/** routeId is set for Google Cast devices, control for DLNA ones. */
data class Device(val name: String, val control: String, val routeId: String? = null)

/** DLNA casting: the TV pulls audio from a small server on this phone. */
object Cast {
    var device by mutableStateOf<Device?>(null)
        private set
    var onChange: ((Device?) -> Unit)? = null
    fun select(d: Device?) { val old = device; device = d; if (old != d) onChange?.invoke(old) }

    /** Asks the network for media renderers. Blocking, about 3 seconds. */
    fun discover(): List<Device> = DatagramSocket().use { s ->
        s.soTimeout = 3000
        val ask = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: $AVT\r\n\r\n".toByteArray()
        repeat(2) { s.send(DatagramPacket(ask, ask.size, InetAddress.getByName("239.255.255.250"), 1900)) }
        val found = mutableSetOf<String>()
        val end = System.currentTimeMillis() + 3500
        runCatching {
            while (System.currentTimeMillis() < end) {
                val p = DatagramPacket(ByteArray(2048), 2048)
                s.receive(p)
                Regex("(?im)^location:\\s*(\\S+)").find(String(p.data, 0, p.length))?.let { found += it.groupValues[1] }
            }
        }
        found.mapNotNull { runCatching { describe(it) }.getOrNull() }
    }

    private fun describe(location: String): Device? {
        val c = URL(location).openConnection()
        c.connectTimeout = 3000; c.readTimeout = 3000
        val xml = c.getInputStream().bufferedReader().use { it.readText() }
        fun tag(name: String, from: String) = Regex("<$name>(.*?)</$name>", RegexOption.DOT_MATCHES_ALL).find(from)?.groupValues?.get(1)?.trim()
        val service = xml.split("<service>").firstOrNull { AVT in it } ?: return null
        return Device(tag("friendlyName", xml) ?: "TV", URL(URL(location), tag("controlURL", service) ?: return null).toString())
    }

    /** One AVTransport command. Blocking. */
    fun send(d: Device, action: String, args: String = "") {
        val body = """<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:$action xmlns:u="$AVT"><InstanceID>0</InstanceID>$args</u:$action></s:Body></s:Envelope>"""
        val c = URL(d.control).openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 5000; c.readTimeout = 10000; c.doOutput = true
            c.setRequestProperty("Content-Type", "text/xml; charset=\"utf-8\"")
            c.setRequestProperty("SOAPACTION", "\"$AVT#$action\"")
            c.outputStream.use { it.write(body.toByteArray()) }
            check(c.responseCode == 200) { "$action failed: ${c.responseCode}" }
        } finally { c.disconnect() }
    }

    // Only the song being cast is served, under a path made from its id
    @Volatile private var song: Pair<String, String>? = null
    private var server: ServerSocket? = null

    fun url(host: String, id: String, query: String): String {
        val s = server ?: ServerSocket(0).also { open ->
            server = open
            thread { while (!open.isClosed) runCatching { val client = open.accept(); thread { runCatching { serve(client) } } } }
        }
        song = id to query
        val ip = DatagramSocket().use { it.connect(InetAddress.getByName(host), 1900); it.localAddress.hostAddress }
        return "http://$ip:${s.localPort}/$id.m4a"
    }

    fun load(d: Device, id: String, query: String, title: String) {
        val url = url(URL(d.control).host, id, query)
        val meta = """<DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/"><item id="0" parentID="-1" restricted="1"><dc:title>${htmlEncode(title)}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class><res protocolInfo="http-get:*:audio/mp4:*">$url</res></item></DIDL-Lite>"""
        runCatching { send(d, "Stop") }
        send(d, "SetAVTransportURI", "<CurrentURI>$url</CurrentURI><CurrentURIMetaData>${htmlEncode(meta)}</CurrentURIMetaData>")
    }

    fun close() { server?.close(); server = null; song = null }

    private fun serve(client: Socket) = client.use {
        val input = it.getInputStream().bufferedReader()
        val request = input.readLine() ?: return@use
        var range: String? = null
        while (true) {
            val line = input.readLine()
            if (line.isNullOrEmpty()) break
            if (line.startsWith("Range:", true)) range = line.substringAfter(':').trim()
        }
        val (id, query) = song ?: return@use
        if ("/$id.m4a" !in request) return@use
        val up = URL(YouTube.castUrl(id, query)).openConnection() as HttpURLConnection
        up.setRequestProperty("User-Agent", YoutubeParsingHelper.getVisionOsUserAgent(null))
        up.setRequestProperty("Range", range ?: "bytes=0-")
        val out = it.getOutputStream()
        val length = up.contentLengthLong
        val head = StringBuilder(if (range != null) "HTTP/1.1 206 Partial Content\r\n" else "HTTP/1.1 200 OK\r\n")
        head.append("Content-Type: audio/mp4\r\nAccept-Ranges: bytes\r\nConnection: close\r\ntransferMode.dlna.org: Streaming\r\n")
        if (length >= 0) head.append("Content-Length: $length\r\n")
        if (range != null) up.getHeaderField("Content-Range")?.let { r -> head.append("Content-Range: $r\r\n") }
        out.write(head.append("\r\n").toString().toByteArray())
        if (!request.startsWith("HEAD")) up.inputStream.use { data -> data.copyTo(out) }
        up.disconnect()
    }
}

@Composable
fun CastDialog(onClose: () -> Unit) {
    val context = LocalContext.current
    val permission = "android.permission.ACCESS_LOCAL_NETWORK"
    var allowed by remember { mutableStateOf(android.os.Build.VERSION.SDK_INT < 37 ||
        context.checkSelfPermission(permission) == android.content.pm.PackageManager.PERMISSION_GRANTED) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(permission) }
    var scan by remember { mutableIntStateOf(0) }
    var cast by remember { mutableStateOf(emptyList<Device>()) }
    DisposableEffect(allowed, scan) {
        val stop = if (allowed) GoogleCast.discover(context) { cast = it } else ({})
        onDispose { stop() }
    }
    val dlna by produceState<List<Device>?>(null, allowed, scan) {
        value = null
        if (allowed) value = withContext(Dispatchers.IO) { runCatching { Cast.discover() }.getOrDefault(emptyList()) }
    }
    AlertDialog(onClose,
        title = { Text("Play on") },
        text = {
            Column {
                // A TV found both ways is listed once, as Google Cast
                val list = (cast + dlna.orEmpty()).distinctBy { it.name }
                if (!allowed) Text("Allow Nearby devices to find your TV.")
                else if (dlna == null) LinearProgressIndicator(Modifier.fillMaxWidth())
                else if (list.isEmpty()) Text("No TVs or speakers found. Check that they're on the same Wi-Fi.")
                if (allowed) list.forEach { d ->
                    TextButton({ Cast.select(d); onClose() }, Modifier.fillMaxWidth()) {
                        Text(if (d == Cast.device) "${d.name} (playing)" else d.name, Modifier.fillMaxWidth())
                    }
                }
                if (Cast.device != null) TextButton({ Cast.select(null); onClose() }) { Text("Play on this phone") }
            }
        },
        confirmButton = { TextButton({ if (allowed) scan++ else ask.launch(permission) }) { Text("Search again") } },
        dismissButton = { TextButton(onClose) { Text("Close") } })
}
