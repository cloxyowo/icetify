package com.icetify

import android.content.Context
import android.graphics.*

/** Widgets can't run the app's shaders, so its look is painted into bitmaps. */
object WidgetArt {
    private fun scale(context: Context) = context.resources.displayMetrics.density.coerceAtMost(2.5f)

    private fun blank(w: Int, h: Int) = Bitmap.createBitmap(w.coerceAtLeast(1), h.coerceAtLeast(1), Bitmap.Config.ARGB_8888)

    private fun smooth() = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)

    /** Fills the area, cropping the picture rather than stretching it. */
    private fun Canvas.crop(art: Bitmap, w: Float, h: Float, paint: Paint) {
        val k = maxOf(w / art.width, h / art.height)
        val m = Matrix()
        m.setScale(k, k)
        m.postTranslate((w - art.width * k) / 2, (h - art.height * k) / 2)
        drawBitmap(art, m, paint)
    }

    private fun Canvas.gradient(w: Float, h: Float, colors: IntArray, diagonal: Boolean = false) {
        val paint = smooth()
        paint.shader = LinearGradient(0f, 0f, if (diagonal) w else 0f, h, colors, null, Shader.TileMode.CLAMP)
        drawRect(0f, 0f, w, h, paint)
    }

    /** Rounded corners, plus the app's bright glass rim if asked. */
    private fun round(src: Bitmap, radius: Float, rim: Float = 0f): Bitmap {
        val out = blank(src.width, src.height)
        val canvas = Canvas(out)
        val rect = RectF(0f, 0f, src.width.toFloat(), src.height.toFloat())
        val paint = smooth()
        paint.shader = BitmapShader(src, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
        canvas.drawRoundRect(rect, radius, radius, paint)
        if (rim > 0) {
            val edge = smooth()
            edge.style = Paint.Style.STROKE
            edge.strokeWidth = rim
            edge.shader = LinearGradient(0f, 0f, rect.right, rect.bottom,
                intArrayOf(0x8CFFFFFF.toInt(), 0x10FFFFFF, 0x40FFFFFF), null, Shader.TileMode.CLAMP)
            rect.inset(rim / 2, rim / 2)
            canvas.drawRoundRect(rect, radius - rim / 2, radius - rim / 2, edge)
        }
        return out
    }

    /** The app's backdrop: coloured glows and blurred artwork under a sheet of glass. */
    fun glass(context: Context, width: Int, height: Int, art: Bitmap?, festive: Boolean): Bitmap {
        val d = scale(context)
        val out = blank((width * d).toInt(), (height * d).toInt())
        val canvas = Canvas(out)
        val w = out.width.toFloat()
        val h = out.height.toFloat()
        canvas.drawColor(0xFF070A14.toInt())
        fun orb(color: Long, x: Float, y: Float) {
            val paint = smooth()
            paint.shader = RadialGradient(w * x, h * y, w * 0.6f, color.toInt(), 0, Shader.TileMode.CLAMP)
            canvas.drawRect(0f, 0f, w, h, paint)
        }
        orb(if (festive) 0xCCD11F3A else 0xCC6B4CE6, 0.1f, 0.1f)
        orb(if (festive) 0xBB128A4A else 0xBB1FA2C9, 0.85f, 0.7f)
        orb(if (festive) 0x99E0A030 else 0x88D0457A, 0.35f, 1.1f)
        if (art != null) {
            // Shrinking and enlarging in two steps gives a soft blur
            val tiny = Bitmap.createScaledBitmap(art, 12, 12, true)
            val soft = Bitmap.createScaledBitmap(tiny, 64, 64, true)
            val paint = smooth()
            paint.alpha = 150
            canvas.crop(soft, w, h, paint)
        }
        canvas.drawColor(0x33101828)
        canvas.gradient(w, h, intArrayOf(0x2EFFFFFF, 0x08FFFFFF))
        return round(out, 28 * d, 1.2f * d)
    }

    /** Square cover, with the app's blue-to-violet gradient while there's no picture. */
    fun cover(context: Context, side: Int, art: Bitmap?): Bitmap {
        val d = scale(context)
        val out = blank((side * d).toInt(), (side * d).toInt())
        val canvas = Canvas(out)
        val s = out.width.toFloat()
        canvas.gradient(s, s, intArrayOf(0xFF4FA8E8.toInt(), 0xFF7B5CE0.toInt()), true)
        if (art != null) canvas.crop(art, s, s, smooth())
        return round(out, 18 * d)
    }

    /** Full-bleed cover that darkens toward the bottom so the name stays readable. */
    fun poster(context: Context, width: Int, height: Int, art: Bitmap?): Bitmap {
        val d = scale(context)
        val out = blank((width * d).toInt(), (height * d).toInt())
        val canvas = Canvas(out)
        val w = out.width.toFloat()
        val h = out.height.toFloat()
        canvas.gradient(w, h, intArrayOf(0xFF4FA8E8.toInt(), 0xFF7B5CE0.toInt()), true)
        if (art != null) canvas.crop(art, w, h, smooth())
        canvas.gradient(w, h, intArrayOf(0, 0x22070A14, 0xF2070A14.toInt()))
        return round(out, 28 * d, 1.2f * d)
    }
}
