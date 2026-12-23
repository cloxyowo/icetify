package com.icetify

import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import kotlin.math.pow
import kotlin.math.roundToInt
import android.graphics.RenderEffect as AndroidEffect

val Ice = Color(0xFF9BD8FF)
val Ink = Color(0xFF070A14)
val Dim = Color(0xB3FFFFFF)

var festive by mutableStateOf(false)
var sleepAt by mutableLongStateOf(0L)

/** What the glass looks through: a recorded layer and where it sits. */
class Backdrop(val layer: GraphicsLayer) {
    var coords by mutableStateOf<LayoutCoordinates?>(null)
}

@Composable
fun rememberBackdrop(): Backdrop {
    val layer = rememberGraphicsLayer()
    return remember(layer) { Backdrop(layer) }
}

fun Modifier.source(b: Backdrop) = onGloballyPositioned { b.coords = it }.drawWithContent {
    b.layer.record { this@drawWithContent.drawContent() }
    drawLayer(b.layer)
}

/** How deep a point lies in a rounded rectangle, and which way is out. The same shaders as glass.rs on Windows. */
private const val SHAPE = """
uniform float2 corner;
uniform float2 size;
uniform float radius;
uniform float edge;
float3 shape(float2 p) {
    float2 h = size * 0.5;
    float2 c = p - corner - h;
    float r = min(radius, min(h.x, h.y));
    float2 q = abs(c) - h + r;
    bool curved = q.x > 0.0 && q.y > 0.0;
    float far = curved ? length(q) : max(q.x, q.y);
    float2 n = curved ? q / max(far, 0.001) : (q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0));
    return float3(n * sign(c), r - far);
}
"""

/** Clear in the middle. The rim shows what lies further in, mirrored, and pulls the colours apart like a thick piece of glass. */
private const val LENS = SHAPE + """
uniform shader content;
uniform float amount;
uniform float split;
half4 main(float2 p) {
    float3 s = shape(p);
    float t = clamp(1.0 - s.z / edge, 0.0, 1.0);
    float2 by = s.xy * t * t * amount;
    half4 g = content.eval(p - by);
    half4 a = content.eval(p - by * (1.0 + split));
    half4 b = content.eval(p - by * (1.0 + split * 0.5));
    half4 d = content.eval(p - by * (1.0 - split * 0.5));
    half4 e = content.eval(p - by * (1.0 - split));
    return half4((a.r + b.r) / 2.0, (b.g + g.g + d.g) / 3.0, (d.b + e.b) / 2.0, g.a);
}
"""

/** Keeps the rim free of the blur, so it stays clear. */
private const val MIDDLE = SHAPE + """
uniform shader content;
half4 main(float2 p) { return content.eval(p) * half(smoothstep(edge * 0.35, edge, shape(p).z)); }
"""

/** The light in the glass: a thin bright rim, and a soft glow inside that is strongest at the lower right. */
private const val SHEEN = SHAPE + """
uniform float light;
uniform float line;
half4 main(float2 p) {
    float3 s = shape(p);
    float2 n = s.xy;
    float t = clamp(1.0 - s.z / edge, 0.0, 1.0);
    float glow = t * t * (0.16 + 0.14 * n.x + 0.12 * n.y + 0.07 * abs(n.x));
    float rim = (1.0 - smoothstep(line * 0.6, line * 1.5, s.z)) * clamp(0.42 + 0.22 * n.x + 0.18 * n.y + 0.26 * abs(n.y), 0.0, 1.0);
    return half4(half(clamp(glow + rim, 0.0, 1.0) * light));
}
"""

/** The shaders need Android 13. Older versions don't even know their type, so only this class mentions it, and only [newLiquid] makes one. */
@android.annotation.TargetApi(33)
private class Liquid {
    private val lens = RuntimeShader(LENS)
    private val middle = RuntimeShader(MIDDLE)
    private val light = RuntimeShader(SHEEN)

    private fun fit(shader: RuntimeShader, r: Rect, radius: Float, edge: Float) {
        shader.setFloatUniform("corner", r.left, r.top)
        shader.setFloatUniform("size", r.width, r.height)
        shader.setFloatUniform("radius", radius)
        shader.setFloatUniform("edge", edge)
    }
    fun bend(size: Size, radius: Float, edge: Float, amount: Float, split: Float): AndroidEffect {
        fit(lens, Rect(Offset.Zero, size), radius, edge)
        lens.setFloatUniform("amount", amount)
        lens.setFloatUniform("split", split)
        return AndroidEffect.createRuntimeShaderEffect(lens, "content")
    }
    /** A clear, bent rim around a blurred middle, so what is written on the glass stays readable. */
    fun frosted(size: Size, radius: Float, edge: Float, soft: Float): AndroidEffect {
        fit(middle, Rect(Offset.Zero, size), radius, edge)
        val blurred = AndroidEffect.createChainEffect(AndroidEffect.createRuntimeShaderEffect(middle, "content"),
            AndroidEffect.createBlurEffect(soft, soft, Shader.TileMode.CLAMP))
        return AndroidEffect.createBlendModeEffect(bend(size, radius, edge, edge * 1.25f, 0.2f), blurred, android.graphics.BlendMode.SRC_OVER)
    }
    fun sheen(r: Rect, radius: Float, edge: Float, strength: Float, line: Float): Brush {
        fit(light, r, radius, edge)
        light.setFloatUniform("light", strength)
        light.setFloatUniform("line", line)
        return ShaderBrush(light)
    }
}

// Any, because Android 12 and older crash on the mere type
private fun newLiquid(): Any? = if (Build.VERSION.SDK_INT >= 33) Liquid() else null

private val Coal = Color(0xFF0A0A0B)
private val rim = Brush.linearGradient(listOf(Color(0x8CFFFFFF), Color(0x26FFFFFF), Color(0x99FFFFFF)))

/** Glass that shows and bends what lies below. Dark for bars that songs pass under. Bends on Android 13+, blurs on 12, plain tint below. */
fun Modifier.glass(b: Backdrop, corner: Dp = 28.dp, dark: Boolean = true): Modifier = composed {
    val layer = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    val liquid = remember { newLiquid() }
    // Inside a recording made the short way, sizes in dp ask each other forever and the app crashes
    val screen = LocalDensity.current
    val shape = RoundedCornerShape(corner)
    onGloballyPositioned { me ->
        b.coords?.takeIf { it.isAttached }?.let { at = it.localPositionOf(me, Offset.Zero) }
    }.clip(shape).drawBehind {
        if (Build.VERSION.SDK_INT >= 31) {
            val soft = 9.dp.toPx()
            val fx = if (Build.VERSION.SDK_INT >= 33 && liquid is Liquid) liquid.frosted(size, corner.toPx(), minOf(20.dp.toPx(), size.height / 4), soft)
                else AndroidEffect.createBlurEffect(soft, soft, Shader.TileMode.CLAMP)
            layer.renderEffect = fx.asComposeRenderEffect()
            layer.record(screen, layoutDirection, IntSize(size.width.roundToInt(), size.height.roundToInt())) {
                translate(-at.x, -at.y) { drawLayer(b.layer) }
            }
            drawLayer(layer)
            drawRect(if (dark) Color(0x800A0A0B) else Color(0x1FFFFFFF))
        } else drawRect(if (dark) Color(0xE6101016) else Color(0xE61D2233))
        if (Build.VERSION.SDK_INT >= 33 && liquid is Liquid)
            drawRect(liquid.sheen(Rect(Offset.Zero, size), corner.toPx(), minOf(26.dp.toPx(), size.height / 3), 0.75f, 1.dp.toPx()))
    }.then(if (liquid == null) Modifier.border(1.dp, rim, shape) else Modifier)
}

/**
 * The black tab bar. A thick drop of glass lies over the chosen tab and sticks out of the bar, so the light around it shines in.
 * It stretches when it moves on to another tab.
 */
@Composable
fun TabBar(tabs: List<Pair<String, ImageVector>>, selected: Int, backdrop: Backdrop, onPick: (Int) -> Unit) {
    val layer = rememberGraphicsLayer()
    val liquid = remember { newLiquid() }
    var at by remember { mutableStateOf(Offset.Zero) }
    val screen = LocalDensity.current // see glass
    val images = tabs.map { rememberVectorPainter(it.second) }
    val measurer = rememberTextMeasurer()
    val names = remember(tabs, measurer) { tabs.map { measurer.measure(it.first, TextStyle(fontSize = 11.sp, fontWeight = FontWeight.SemiBold)) } }
    // The edge that leads the way is quicker
    val way = remember { intArrayOf(selected, 1) }
    if (way[0] != selected) { way[1] = if (selected > way[0]) 1 else 0; way[0] = selected }
    BoxWithConstraints(Modifier.fillMaxWidth().height(74.dp)) {
        val end = 14.dp // the glass never covers the round ends of the bar
        val wide = (maxWidth - end * 2) * 0.25f // the chosen tab takes more room
        val small = (maxWidth - end * 2 - wide) / (tabs.size - 1)
        val left by animateDpAsState(end + small * selected, spring(0.7f, if (way[1] == 1) 350f else 600f), label = "left")
        val right by animateDpAsState(end + small * selected + wide, spring(0.7f, if (way[1] == 1) 600f else 350f), label = "right")
        val middles = tabs.indices.map { i ->
            animateDpAsState(end + when { i < selected -> small * (i + 0.5f); i == selected -> small * i + wide / 2; else -> wide + small * (i - 0.5f) },
                spring(0.85f, 300f), label = "middle")
        }
        val lit = tabs.indices.map { animateFloatAsState(if (it == selected) 1f else 0f, tween(250), label = "lit") }
        Box(Modifier.fillMaxSize().onGloballyPositioned { me ->
            backdrop.coords?.takeIf { it.isAttached }?.let { at = it.localPositionOf(me, Offset.Zero) }
        }.drawBehind {
            val bar = Rect(0f, 11.dp.toPx(), size.width, size.height - 11.dp.toPx())
            val icon = 23.dp.toPx()
            fun DrawScope.image(i: Int, middle: Offset, color: Color) = translate(middle.x - icon / 2, middle.y - icon / 2) {
                with(images[i]) { draw(Size(icon, icon), colorFilter = ColorFilter.tint(color)) }
            }
            fun DrawScope.bar() {
                drawRoundRect(Coal, bar.topLeft, bar.size, CornerRadius(bar.height / 2))
                for (i in tabs.indices) if (lit[i].value < 1f)
                    image(i, Offset(middles[i].value.toPx(), bar.center.y), Color(0xFF77777C).copy(alpha = 1f - lit[i].value))
            }
            bar()
            // Glass keeps its volume: longer is thinner
            val length = (right - left).toPx().coerceAtLeast(30.dp.toPx())
            val tall = (size.height * (wide.toPx() / length).pow(0.35f)).coerceIn(size.height * 0.82f, size.height)
            val r = Rect(Offset(left.toPx(), (size.height - tall) / 2), Size(length, tall))
            val round = tall * 0.38f
            val outline = Path().apply { addRoundRect(RoundRect(r, CornerRadius(round))) }
            val gathered = Color(0x42FFFFFF)
            if (Build.VERSION.SDK_INT >= 33 && liquid is Liquid) {
                layer.renderEffect = liquid.bend(r.size, round, tall * 0.146f, tall * 0.13f, 0.1f).asComposeRenderEffect()
                layer.record(screen, layoutDirection, IntSize(r.width.roundToInt(), r.height.roundToInt())) {
                    translate(-at.x - r.left, -at.y - r.top) { drawLayer(backdrop.layer) }
                    drawRect(gathered)
                    translate(-r.left, -r.top) { bar() }
                }
                clipPath(outline) { translate(r.left, r.top) { drawLayer(layer) } }
                drawRoundRect(liquid.sheen(r, round, tall * 0.2f, 1f, 1.dp.toPx()), r.topLeft, r.size, CornerRadius(round))
            } else {
                clipPath(outline) { drawRect(gathered, r.topLeft, r.size); bar() }
                drawPath(outline, rim, style = Stroke(1.dp.toPx()))
            }
            for (i in tabs.indices) {
                val seen = lit[i].value
                if (seen <= 0f) continue
                val middle = Offset(middles[i].value.toPx(), bar.center.y - 8.dp.toPx() * seen)
                drawCircle(Brush.radialGradient(listOf(Color.White.copy(alpha = 0.28f * seen), Color.Transparent), middle, icon), icon, middle)
                image(i, middle, Color.White.copy(alpha = seen))
                drawText(names[i], Color.White.copy(alpha = seen), Offset(middle.x - names[i].size.width / 2f, bar.center.y + 7.dp.toPx()))
            }
        })
        Row(Modifier.fillMaxSize().padding(horizontal = end)) {
            tabs.forEachIndexed { i, (name, _) ->
                Box(Modifier.width(if (i == selected) wide else small).fillMaxHeight()
                    .clickable(null, null, role = Role.Tab) { onPick(i) }.semantics { contentDescription = name; this.selected = i == selected })
            }
        }
    }
}

/** Clickable that squishes and springs back. */
fun Modifier.press(onClick: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    val s by animateFloatAsState(if (down) 0.92f else 1f, spring(0.45f, Spring.StiffnessMediumLow), label = "press")
    graphicsLayer { scaleX = s; scaleY = s }.clickable(source, null, role = Role.Button, onClick = onClick)
}

/** Slowly drifting, blurred artwork: gives the glass colour to bend. */
@Composable
fun Aurora(art: String, modifier: Modifier = Modifier) {
    val move = rememberInfiniteTransition(label = "aurora")
    val t by move.animateFloat(0f, 1f, infiniteRepeatable(tween(14000), RepeatMode.Reverse), label = "t")
    Box(modifier.fillMaxSize().background(Ink)) {
        Box(Modifier.fillMaxSize().drawBehind {
            fun orb(c: Color, x: Float, y: Float) {
                val o = Offset(size.width * x, size.height * y)
                drawCircle(Brush.radialGradient(listOf(c, Color.Transparent), o, size.width * 0.8f), size.width * 0.8f, o)
            }
            orb(Color(if (festive) 0x99D11F3A else 0x886B4CE6), 0.1f + 0.4f * t, 0.15f)
            orb(Color(if (festive) 0x88128A4A else 0x771FA2C9), 0.9f - 0.3f * t, 0.6f + 0.1f * t)
            orb(Color(if (festive) 0x66E0A030 else 0x55D0457A), 0.2f + 0.5f * t, 0.95f)
        })
        androidx.compose.animation.Crossfade(art, animationSpec = tween(800), label = "bg") {
            if (it.isNotEmpty()) AsyncImage(it, null, Modifier.fillMaxSize().graphicsLayer {
                scaleX = 1.3f + 0.15f * t; scaleY = scaleX; alpha = 0.55f
            }.blur(70.dp), contentScale = ContentScale.Crop)
        }
    }
}

private fun icon(d: String) = ImageVector.Builder("i", 24.dp, 24.dp, 24f, 24f)
    .addPath(addPathNodes(d), fill = SolidColor(Color.White)).build()

object Icons {
    val Play = icon("M8,5v14l11,-7z")
    val Pause = icon("M6,19h4V5H6zM14,5v14h4V5z")
    val Next = icon("M6,18l8.5,-6L6,6zM16,6v12h2V6z")
    val Prev = icon("M6,6h2v12H6zM9.5,12l8.5,6V6z")
    val Heart = icon("M12,21.35l-1.45,-1.32C5.4,15.36 2,12.28 2,8.5 2,5.42 4.42,3 7.5,3c1.74,0 3.41,0.81 4.5,2.09C13.09,3.81 14.76,3 16.5,3 19.58,3 22,5.42 22,8.5c0,3.78 -3.4,6.86 -8.55,11.54z")
    val Close = icon("M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z")
    val Down = icon("M7.41,8.59L12,13.17l4.59,-4.58L18,10l-6,6 -6,-6z")
    val More = icon("M3,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M10,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0M17,12a2,2 0,1 0,4 0a2,2 0,1 0,-4 0")
    val Shuffle = icon("M10.59,9.17L5.41,4 4,5.41l5.17,5.17zM14.5,4l2.04,2.04L4,18.59 5.41,20 17.96,7.46 20,9.5V4zM14.83,13.41l-1.41,1.41 3.13,3.13L14.5,20H20v-5.5l-2.04,2.04z")
    val Gear = icon("M19.14,12.94c0.04,-0.3 0.06,-0.61 0.06,-0.94c0,-0.32 -0.02,-0.64 -0.07,-0.94l2.03,-1.58c0.18,-0.14 0.23,-0.41 0.12,-0.61l-1.92,-3.32c-0.12,-0.22 -0.37,-0.29 -0.59,-0.22l-2.39,0.96c-0.5,-0.38 -1.03,-0.7 -1.62,-0.94L14.4,2.81c-0.04,-0.24 -0.24,-0.41 -0.48,-0.41h-3.84c-0.24,0 -0.43,0.17 -0.47,0.41L9.25,5.35C8.66,5.59 8.12,5.92 7.63,6.29L5.24,5.33c-0.22,-0.08 -0.47,0 -0.59,0.22L2.74,8.87C2.62,9.08 2.66,9.34 2.86,9.48l2.03,1.58C4.84,11.36 4.8,11.69 4.8,12s0.02,0.64 0.07,0.94l-2.03,1.58c-0.18,0.14 -0.23,0.41 -0.12,0.61l1.92,3.32c0.12,0.22 0.37,0.29 0.59,0.22l2.39,-0.96c0.5,0.38 1.03,0.7 1.62,0.94l0.36,2.54c0.05,0.24 0.24,0.41 0.48,0.41h3.84c0.24,0 0.44,-0.17 0.47,-0.41l0.36,-2.54c0.59,-0.24 1.13,-0.56 1.62,-0.94l2.39,0.96c0.22,0.08 0.47,0 0.59,-0.22l1.92,-3.32c0.12,-0.22 0.07,-0.47 -0.12,-0.61L19.14,12.94zM12,15.6c-1.98,0 -3.6,-1.62 -3.6,-3.6s1.62,-3.6 3.6,-3.6s3.6,1.62 3.6,3.6S13.98,15.6 12,15.6z")
    val Get = icon("M5,20h14v-2H5zM19,9h-4V3H9v6H5l7,7z")
    val Grip = icon("M20,9H4v2h16zM4,15h16v-2H4z")
    val Home = icon("M10,20v-6h4v6h5v-8h3L12,3 2,12h3v8z")
    val Compass = icon("M12,2A10,10 0,0 0,2 12A10,10 0,0 0,12 22A10,10 0,0 0,22 12A10,10 0,0 0,12 2zM16.6,7.4L14,14L7.4,16.6L10,10zM12,10.9A1.1,1.1 0,0 0,10.9 12A1.1,1.1 0,0 0,12 13.1A1.1,1.1 0,0 0,13.1 12A1.1,1.1 0,0 0,12 10.9z")
    val Clock = icon("M13,3a9,9 0,0 0,-9 9H1l3.89,3.89 0.07,0.14L9,12H6a7,7 0,1 1,2.05 4.95l-1.41,1.41A9,9 0,1 0,13 3zM12,8v5l4.28,2.54 0.72,-1.21 -3.5,-2.08V8z")
    val Lists = icon("M15,6H3v2h12V6zM15,10H3v2h12v-2zM3,16h8v-2H3v2zM17,6v8.18c-0.31,-0.11 -0.65,-0.18 -1,-0.18c-1.66,0 -3,1.34 -3,3s1.34,3 3,3s3,-1.34 3,-3V8h3V6h-5z")
    val Repeat = icon("M7,7h10v3l4,-4 -4,-4v3H5v6h2zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2z")
}

@Composable
fun IconTap(image: ImageVector, label: String, tint: Color = Color.White, size: Dp = 24.dp, onClick: () -> Unit) {
    Box(Modifier.size(maxOf(size + 16.dp, 44.dp)).clip(CircleShape).press(onClick), Alignment.Center) {
        Icon(image, label, Modifier.size(size), tint)
    }
}

@Composable
fun Heart(on: Boolean, size: Dp = 22.dp, onClick: () -> Unit) {
    val tint by androidx.compose.animation.animateColorAsState(if (on) Color(0xFFFF4D74) else Color(0x55FFFFFF), label = "tint")
    val pop = remember { Animatable(1f) }
    var seen by remember { mutableStateOf(on) }
    LaunchedEffect(on) {
        if (on && !seen) { pop.animateTo(1.45f, tween(110)); pop.animateTo(1f, spring(0.35f)) } else pop.snapTo(1f)
        seen = on
    }
    Box(Modifier.graphicsLayer { scaleX = pop.value; scaleY = pop.value }) {
        IconTap(Icons.Heart, if (on) "Remove from favorites" else "Add to favorites", tint, size, onClick)
    }
}

@Composable
fun Snow() {
    val t by produceState(0L) { while (true) withFrameMillis { value = it } }
    val flakes = remember { List(90) { Triple(Math.random().toFloat(), Math.random().toFloat(), Math.random().toFloat()) } }
    Canvas(Modifier.fillMaxSize()) {
        val s = (t % 1_000_000) / 1000f
        flakes.forEachIndexed { i, (x, y, z) ->
            drawCircle(Color.White.copy(alpha = 0.35f + 0.5f * z), (1.5f + 2.5f * z).dp.toPx(),
                Offset(x * size.width + kotlin.math.sin(s + i) * 14.dp.toPx(),
                    (y + s * (0.04f + 0.08f * z)) % 1f * size.height))
        }
    }
}
