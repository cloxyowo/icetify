package com.icetify

import android.content.Context
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import org.json.JSONArray
import java.nio.ByteBuffer
import kotlin.math.*

/** The equalizer's settings: ten bands, in decibels. The same bands and presets as on Windows. */
object Sound {
    const val LOUD = 12f
    val hertz = doubleArrayOf(31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0)
    val names = listOf("31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k")
    val presets: List<Pair<String, List<Float>>> = listOf(
        "Flat" to List(10) { 0f },
        "Bass boost" to listOf(7f, 6f, 5f, 3f, 1f, 0f, 0f, 0f, 0f, 0f),
        "Treble boost" to listOf(0f, 0f, 0f, 0f, 0f, 1f, 3f, 5f, 6f, 7f),
        "Vocals" to listOf(-3f, -2f, -1f, 1f, 3f, 4f, 4f, 3f, 1f, 0f),
        "Jazz" to listOf(3f, 2f, 1f, 2f, -1f, -1f, 0f, 1f, 2f, 3f),
        "Rock" to listOf(5f, 4f, 3f, 1f, -1f, -1f, 1f, 3f, 4f, 4f),
        "Pop" to listOf(-1f, 0f, 2f, 3f, 4f, 3f, 1f, 0f, 1f, 1f),
        "Hip-hop" to listOf(6f, 5f, 3f, 2f, -1f, -1f, 1f, 0f, 2f, 3f),
        "Electronic" to listOf(5f, 4f, 2f, 0f, -2f, 1f, 0f, 2f, 4f, 5f),
        "Acoustic" to listOf(4f, 3f, 2f, 1f, 1f, 1f, 2f, 2f, 2f, 1f),
        "Classical" to listOf(4f, 3f, 2f, 1f, 0f, 0f, 0f, 1f, 2f, 3f))

    var on by mutableStateOf(false)
        private set
    var bands by mutableStateOf(List(10) { 0f })
        private set
    /** What was set by hand, kept while trying the presets. */
    var own by mutableStateOf(List(10) { 0f })
        private set

    /** What the player should do from now on; read on its own thread. */
    @Volatile var wanted: DoubleArray? = null
        private set

    val name get() = if (!on) "Off" else presets.find { it.second == bands }?.first ?: "Custom"

    private fun prefs(context: Context) = context.getSharedPreferences("icetify", Context.MODE_PRIVATE)

    fun load(context: Context) {
        fun read(key: String) = runCatching {
            val a = JSONArray(prefs(context).getString(key, "[]")!!)
            List(10) { a.optDouble(it, 0.0).toFloat().coerceIn(-LOUD, LOUD) }
        }.getOrDefault(List(10) { 0f })
        on = prefs(context).getBoolean("eqOn", false)
        bands = read("eqBands")
        own = read("eqOwn")
        tell()
    }

    private fun tell() { wanted = if (on) DoubleArray(10) { bands[it].toDouble() } else null }

    fun set(context: Context, on: Boolean = this.on, bands: List<Float> = this.bands, byHand: Boolean = false) {
        this.on = on
        this.bands = bands
        if (byHand) own = bands
        tell()
        fun text(list: List<Float>) = JSONArray(list.map { it.toDouble() }).toString()
        prefs(context).edit().putBoolean("eqOn", on).putString("eqBands", text(this.bands)).putString("eqOwn", text(own)).apply()
    }
}

/** One bell of the curve, after the "Audio EQ Cookbook". */
private class Bell(hertz: Double, db: Double, rate: Double) {
    val b0: Double
    val b1: Double
    val b2: Double
    val a2: Double

    init {
        if (db == 0.0 || hertz >= rate * 0.49) { b0 = 1.0; b1 = 0.0; b2 = 0.0; a2 = 0.0 }
        else {
            val a = 10.0.pow(db / 40)
            val w = 2 * PI * hertz / rate
            val alpha = sin(w) / (2 * 1.41) // a band reaches to its neighbours
            val a0 = 1 + alpha / a
            b0 = (1 + alpha * a) / a0
            b1 = -2 * cos(w) / a0
            b2 = (1 - alpha * a) / a0
            a2 = (1 - alpha / a) / a0
        }
    }

    fun loudness(hertz: Double, rate: Double): Double {
        val w = 2 * PI * hertz / rate
        fun size(a: Double, b: Double, c: Double) =
            (a + b * cos(w) + c * cos(2 * w)).pow(2) + (b * sin(w) + c * sin(2 * w)).pow(2)
        return 10 * log10(size(b0, b1, b2) / size(1.0, b1, a2))
    }
}

/** Ten bands and a limiter. A port of windows/src/eq.rs, which has the tests. */
class Engine(rate: Int, private val channels: Int) {
    private val rate = rate.toDouble()
    private var target = Sound.wanted ?: DoubleArray(10)
    private val now = target.copyOf()
    private var targetPre = -peak(target) / 2
    private var pre = targetPre
    private var bells = tuned()
    private val memory = Array(10) { DoubleArray(channels * 2) }

    // The limiter hears the music a moment early, so it can turn it down before a peak arrives
    private val n = max(rate / 200, 1)
    private val early = FloatArray(n * channels)
    private val gains = DoubleArray(n) { 1.0 }
    private var at = 0
    private var sum = n.toDouble()
    private var still = n
    private var gain = 1.0
    private var hold = 0
    private val back = 1 - exp(-1 / (0.15 * rate))

    private fun tuned() = Array(10) { Bell(Sound.hertz[it], now[it], rate) }

    /** How much louder the loudest tone gets. */
    private fun peak(bands: DoubleArray): Double {
        val all = Array(10) { Bell(Sound.hertz[it], bands[it], rate) }
        return (0 until 80).map { 20 * 1000.0.pow(it / 79.0) }.filter { it < rate * 0.49 }
            .maxOf { hz -> all.sumOf { it.loudness(hz, rate) } }.coerceAtLeast(0.0)
    }

    /** Forgets the sound so far, after a jump in the song. */
    fun clear() {
        memory.forEach { it.fill(0.0) }
        early.fill(0f)
        gains.fill(1.0)
        sum = n.toDouble(); still = n; gain = 1.0; hold = 0
    }

    fun run(sound: FloatArray, count: Int) {
        val wanted = Sound.wanted
        val next = wanted ?: DoubleArray(10)
        // Half of the boost makes everything else quieter, the limiter takes care of the rest
        if (!next.contentEquals(target)) { target = next; targetPre = -peak(next) / 2 }
        var from = 0
        while (from < count) {
            val to = min(from + 64 * channels, count)
            part(sound, from, to, wanted != null)
            from = to
        }
    }

    private fun part(sound: FloatArray, from: Int, to: Int, on: Boolean) {
        // Glides to new settings, a sudden change would click
        if (!now.contentEquals(target) || pre != targetPre) {
            fun near(now: Double, to: Double) = if (abs(to - now) < 0.02) to else now + (to - now) * 0.06
            for (i in 0 until 10) now[i] = near(now[i], target[i])
            pre = near(pre, targetPre)
            bells = tuned()
        }
        fun calm(v: Double) = if (abs(v) < 1e-15 || !v.isFinite()) 0.0 else v
        for (i in 0 until 10) {
            val m = memory[i]
            if (now[i] == 0.0) { m.fill(0.0); continue }
            val b = bells[i]
            for (ch in 0 until channels) {
                var p = m[ch * 2]
                var q = m[ch * 2 + 1]
                var k = from + ch
                while (k < to) {
                    val x = sound[k].toDouble()
                    val y = b.b0 * x + p
                    p = b.b1 * (x - y) + q
                    q = b.b2 * x - b.a2 * y
                    sound[k] = y.toFloat()
                    k += channels
                }
                m[ch * 2] = calm(p)
                m[ch * 2 + 1] = calm(q)
            }
        }
        if (pre != 0.0) {
            val k = 10.0.pow(pre / 20).toFloat()
            for (i in from until to) sound[i] *= k
        }
        var frame = from
        while (frame + channels <= to) {
            var top = 0f
            if (on) for (ch in 0 until channels) top = max(top, abs(sound[frame + ch]))
            if (top > 1f) { gain = min(gain, 1.0 / top); hold = n }
            else if (hold > 0) hold--
            else if (gain < 1) { gain += (1 - gain) * back; if (gain > 0.9999) gain = 1.0 }
            sum += gain - gains[at]
            gains[at] = gain
            still = if (gain == 1.0) min(still + 1, n) else 0
            if (still >= n) sum = n.toDouble()
            val k = (sum / n).toFloat()
            for (ch in 0 until channels) {
                val late = at * channels + ch
                val out = early[late] * k
                early[late] = sound[frame + ch]
                sound[frame + ch] = out
            }
            at = (at + 1) % n
            frame += channels
        }
    }
}

/** Puts the equalizer between the decoder and the speaker. */
class SoundProcessor : BaseAudioProcessor() {
    private var engine: Engine? = null
    private var made: AudioProcessor.AudioFormat? = null
    private var samples = FloatArray(0)

    // Always in the chain, so it can be switched on in the middle of a song
    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT)
            throw AudioProcessor.UnhandledAudioFormatException(inputAudioFormat)
        return inputAudioFormat
    }

    override fun onFlush(streamMetadata: AudioProcessor.StreamMetadata) {
        val format = inputAudioFormat
        if (engine != null && format == made) { engine?.clear(); return }
        made = format
        engine = if (format.sampleRate > 0 && format.channelCount > 0) Engine(format.sampleRate, format.channelCount) else null
    }

    override fun onReset() { engine = null; made = null }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val count = inputBuffer.remaining() / 2
        if (count == 0) return
        if (samples.size < count) samples = FloatArray(count)
        for (i in 0 until count) samples[i] = inputBuffer.getShort() / 32768f
        engine?.run(samples, count)
        val out = replaceOutputBuffer(count * 2)
        for (i in 0 until count) out.putShort(Math.round(samples[i] * 32768f).coerceIn(-32768, 32767).toShort())
        out.flip()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EqualizerSheet(onClose: () -> Unit) {
    val context = LocalContext.current
    ModalBottomSheet(onDismissRequest = onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Color(0xF2141A2C)) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Switched("Equalizer", Sound.on) { Sound.set(context, on = it) }
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                Sound.presets.forEach { (name, bands) ->
                    Pill(name, Sound.name == name) { Sound.set(context, on = true, bands = bands) }
                }
                Pill("Custom", Sound.name == "Custom") { Sound.set(context, on = true, bands = Sound.own) }
            }
            Row(Modifier.fillMaxWidth().graphicsLayer { alpha = if (Sound.on) 1f else 0.45f }) {
                Sound.names.forEachIndexed { i, name ->
                    Band(name, Sound.bands[i], Modifier.weight(1f)) { db ->
                        Sound.set(context, on = true, bands = Sound.bands.mapIndexed { j, v -> if (j == i) db else v }, byHand = true)
                    }
                }
            }
            if (Cast.device != null) Text("The equalizer only works on this phone, not while casting.", color = Dim, fontSize = 13.sp)
        }
    }
}

/** One band: up is louder, the middle changes nothing. Double tap to go back there. */
@Composable
private fun Band(name: String, db: Float, modifier: Modifier, onChange: (Float) -> Unit) {
    val change by rememberUpdatedState(onChange)
    Column(modifier.semantics { contentDescription = "$name hertz, $db decibels" }, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(if (db == 0f) "0" else if (db % 1f == 0f) "%+d".format(db.toInt()) else "%+.1f".format(db),
            color = if (db == 0f) Dim else Color.White, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
        Canvas(Modifier.fillMaxWidth().height(190.dp).padding(vertical = 8.dp)
            .pointerInput(Unit) {
                fun set(y: Float) {
                    val v = Sound.LOUD * (1 - 2 * y / size.height)
                    change(if (abs(v) < 0.7f) 0f else (Math.round(v * 2) / 2f).coerceIn(-Sound.LOUD, Sound.LOUD))
                }
                detectVerticalDragGestures(onDragStart = { set(it.y) }) { c, _ -> c.consume(); set(c.position.y) }
            }
            .pointerInput(Unit) { detectTapGestures(onDoubleTap = { change(0f) }) }) {
            val x = size.width / 2
            val wide = 5.dp.toPx()
            val y = size.height / 2 * (1 - db / Sound.LOUD)
            drawRoundRect(Color(0x33FFFFFF), Offset(x - wide / 2, 0f), Size(wide, size.height), CornerRadius(wide / 2))
            drawRoundRect(Ice, Offset(x - wide / 2, min(y, size.height / 2)), Size(wide, abs(y - size.height / 2)), CornerRadius(wide / 2))
            drawCircle(Color.White, 8.dp.toPx(), Offset(x, y))
        }
        Text(name, color = Dim, fontSize = 11.sp, maxLines = 1, softWrap = false)
    }
}
