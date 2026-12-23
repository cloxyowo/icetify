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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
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

private const val LENS = """
uniform shader content;
uniform float2 size;
uniform float radius;
uniform float edge;
uniform float amount;
half4 main(float2 p) {
    float2 h = size * 0.5;
    float2 c = p - h;
    float r = min(radius, min(h.x, h.y));
    float2 q = abs(c) - (h - r);
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float t = clamp(1.0 + d / edge, 0.0, 1.0);
    float2 n = (q.x > 0.0 && q.y > 0.0) ? normalize(q) : (q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0));
    return content.eval(p - n * sign(c) * t * t * amount);
}
"""

/** Blur on Android 12+, edge refraction on 13+, plain tint below. */
fun Modifier.glass(b: Backdrop, corner: Dp = 28.dp): Modifier = composed {
    val layer = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    // Any, because Android 12 and older don't have RuntimeShader and crash on the mere type
    val lens = remember<Any?> { if (Build.VERSION.SDK_INT >= 33) RuntimeShader(LENS) else null }
    val shape = RoundedCornerShape(corner)
    onGloballyPositioned { me ->
        b.coords?.takeIf { it.isAttached }?.let { at = it.localPositionOf(me, Offset.Zero) }
    }.clip(shape).drawBehind {
        if (Build.VERSION.SDK_INT >= 31) {
            val px = 14.dp.toPx()
            var fx = AndroidEffect.createBlurEffect(px, px, Shader.TileMode.CLAMP)
            if (Build.VERSION.SDK_INT >= 33 && lens is RuntimeShader) {
                lens.setFloatUniform("size", size.width, size.height)
                lens.setFloatUniform("radius", corner.toPx())
                lens.setFloatUniform("edge", 22.dp.toPx())
                lens.setFloatUniform("amount", 26.dp.toPx())
                fx = AndroidEffect.createChainEffect(AndroidEffect.createRuntimeShaderEffect(lens, "content"), fx)
            }
            layer.renderEffect = fx.asComposeRenderEffect()
            layer.record { translate(-at.x, -at.y) { drawLayer(b.layer) } }
            drawLayer(layer)
            drawRect(Color(0x33101828))
        } else drawRect(Color(0xE6161C2E))
        drawRect(Brush.verticalGradient(listOf(Color(0x2EFFFFFF), Color(0x08FFFFFF))))
    }.border(1.dp, Brush.linearGradient(listOf(Color(0x8CFFFFFF), Color(0x10FFFFFF), Color(0x40FFFFFF))), shape)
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
