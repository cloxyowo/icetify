package com.icetify

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

/** Moves rows of a list by their grip. Rows are known by the keys they have in the list. */
class Reorder(private val list: LazyListState) {
    var held by mutableStateOf<Any?>(null)
        private set
    /** How far the held row is from its place in the list. */
    var offset by mutableFloatStateOf(0f)
        private set
    /** Where the held row will be once the list has caught up. */
    private var due: Int? = null

    /** The keys of the rows that can change places, and what moves one of them. */
    var keys: List<Any> = emptyList()
    var move: (Int, Int) -> Unit = { _, _ -> }

    fun lift(key: Any) { held = key; offset = 0f; due = null }

    fun drop() { held = null; offset = 0f; due = null }

    fun drag(by: Float) { offset += by; settle() }

    private fun settle() {
        val rows = list.layoutInfo.visibleItemsInfo
        val me = rows.find { it.key == held } ?: return
        if (due != null && me.index != due) return
        due = null
        val middle = me.offset + offset + me.size / 2f
        val from = keys.indexOf(me.key)
        val other = rows.find { it.index != me.index && middle >= it.offset && middle < it.offset + it.size && it.key in keys } ?: return
        val to = keys.indexOf(other.key)
        if (from < 0 || to < 0) return
        // The list holds on to its first row, which would scroll along
        val first = list.firstVisibleItemIndex
        if (me.index == first || other.index == first) list.requestScrollToItem(first, list.firstVisibleItemScrollOffset)
        due = other.index
        // Stays under the finger: a row of the same height takes over the other one's place
        offset += if (other.index > me.index) me.offset - (other.offset + other.size - me.size) else me.offset - other.offset
        move(from, to)
    }

    /** Scrolls while a row is held near the top or bottom. */
    suspend fun follow(above: Float, below: Float) {
        while (held != null) {
            withFrameNanos { }
            val info = list.layoutInfo
            val me = info.visibleItemsInfo.find { it.key == held } ?: continue
            val top = me.offset + offset
            val over = when {
                top < info.viewportStartOffset + above -> top - info.viewportStartOffset - above
                top + me.size > info.viewportEndOffset - below -> top + me.size - info.viewportEndOffset + below
                else -> 0f
            }
            if (over != 0f) { offset += list.scrollBy((over / 6).coerceIn(-24f, 24f)); settle() }
        }
    }
}

/** [above] and [below] are the parts of the list that something covers, in pixels. */
@Composable
fun rememberReorder(list: LazyListState, above: Float = 0f, below: Float = 0f): Reorder {
    val reorder = remember(list) { Reorder(list) }
    LaunchedEffect(reorder.held != null, above, below) { reorder.follow(above, below) }
    return reorder
}

/** For the row with this key: follows the finger while held, and glides to its place otherwise. */
fun LazyItemScope.movable(reorder: Reorder, key: Any): Modifier =
    if (reorder.held == key) Modifier.zIndex(1f).graphicsLayer { translationY = reorder.offset; scaleX = 1.02f; scaleY = 1.02f }
        .background(Color(0xF2222C48), RoundedCornerShape(22.dp))
    else Modifier.animateItem()

@Composable
fun Grip(reorder: Reorder, key: Any, onDrop: () -> Unit = {}) {
    val done by rememberUpdatedState(onDrop)
    Box(Modifier.size(36.dp, 44.dp).pointerInput(reorder, key) {
        fun end() { reorder.drop(); done() }
        detectVerticalDragGestures(onDragStart = { reorder.lift(key) }, onDragEnd = { end() }, onDragCancel = { end() }) { c, dy ->
            c.consume()
            reorder.drag(dy)
        }
    }, Alignment.Center) { Icon(Icons.Grip, "Drag to move", Modifier.size(20.dp), Dim) }
}
