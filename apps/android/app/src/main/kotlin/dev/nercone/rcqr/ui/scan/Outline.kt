package dev.nercone.rcqr.ui.scan

import android.graphics.Paint
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.core.Reading

/** The corners of each symbol in sequence in a frame of the camera, x and y one after another, and the size of the frame. */
class Outline(
    val corners: FloatArray,
    val width: Int,
    val height: Int,
    /** The number of each symbol; none if there is only one, which needs no number. */
    val numbers: List<Int> = emptyList(),
    /** The code of each symbol, if it is one in sight. */
    val ids: List<Long> = emptyList(),
) {
    companion object {
        fun of(readings: List<Reading>, width: Int, height: Int): Outline {
            val corners = FloatArray(readings.size * 8) { readings[it / 8].corners[it % 8].toFloat() }
            return Outline(corners, width, height, if (readings.size > 1) List(readings.size) { it + 1 } else emptyList())
        }

        /** Those of the codes that are seen now, with their places in the list as numbers; `null` if none is. */
        fun ofVisible(codes: List<LiveCode>, width: Int, height: Int): Outline? {
            val visible: List<IndexedValue<LiveCode>> = codes.withIndex().filter { it.value.isVisible }
            if (visible.isEmpty()) return null
            val outline: Outline = of(visible.map { it.value.reading }, width, height)
            val numbers: List<Int> = if (codes.size > 1) visible.map { it.index + 1 } else emptyList()
            return Outline(outline.corners, width, height, numbers, visible.map { it.value.id })
        }
    }

    /**
     * The corners in another picture of the same camera at the same moment.
     *
     * A camera crops what its sensor sees to the shape of each picture. Shapes at
     * least as wide as the sensor, which are all that this application asks for,
     * keep the whole width and the same center.
     */
    fun scaledTo(width: Int, height: Int): FloatArray {
        val scale: Float = width.toFloat() / this.width
        return FloatArray(corners.size) { i ->
            if (i % 2 == 0) corners[i] * scale else height / 2f + (corners[i] - this.height / 2f) * scale
        }
    }
}

/** Draws the numbers of symbols. It belongs to one place on the screen, as it keeps what it draws with. */
class NumberPainter {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }

    fun draw(scope: DrawScope, number: Int, at: Offset, color: Color, onColor: Color) = with(scope) {
        drawCircle(color, 16.dp.toPx(), at)
        paint.textSize = 17.dp.toPx()
        paint.color = onColor.toArgb()
        val baseline = at.y - (paint.descent() + paint.ascent()) / 2
        drawContext.canvas.nativeCanvas.drawText(number.toString(), at.x, baseline, paint)
    }
}

/** Draws lines around a symbol, as wide as if nothing was scaled by `scale`. */
fun DrawScope.drawOutline(corners: List<Offset>, color: Color, opacity: Float, scale: Float = 1f) {
    val path = Path()
    corners.forEachIndexed { i, corner ->
        if (i == 0) path.moveTo(corner.x, corner.y) else path.lineTo(corner.x, corner.y)
    }
    path.close()
    // On any picture, one of the two can be seen.
    drawPath(path, Color.White, opacity * 0.9f, Stroke(8.dp.toPx() / scale, join = StrokeJoin.Round))
    drawPath(path, color, opacity, Stroke(4.dp.toPx() / scale, join = StrokeJoin.Round))
}
