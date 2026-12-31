package dev.nercone.rcqr.ui.scan

import android.graphics.Bitmap
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.core.graphics.createBitmap
import java.nio.ByteBuffer

/** What has to be done with an image so that it is upright: first mirroring it, then turning it clockwise. */
class Orientation(val isFlipped: Boolean, val degrees: Int)

/**
 * The picture in which a code was read, which is shown behind the result
 * while the camera is off.
 *
 * @property rotation by how many degrees it has to be turned clockwise to be upright.
 * @property isWhole whether all of it is shown, unlike a frame of the camera, which fills the screen.
 */
class Still(
    val bitmap: Bitmap,
    val outline: Outline,
    val rotation: Int,
    val isMirrored: Boolean,
    val isWhole: Boolean,
) {
    companion object {
        /** The longest side of the picture from an image. No screen shows much more. */
        private const val LONGEST_SIDE = 1280f

        fun of(image: ImageProxy, outline: Outline, isMirrored: Boolean): Still {
            val plane: ImageProxy.PlaneProxy = image.planes[0]
            val row: Int = image.width * plane.pixelStride
            val source: ByteBuffer = plane.buffer.duplicate()
            val pixels: ByteBuffer = ByteBuffer.allocate(row * image.height)
            for (y in 0..<image.height) {
                source.limit(y * plane.rowStride + row).position(y * plane.rowStride)
                pixels.put(source)
            }
            pixels.rewind()
            val bitmap: Bitmap = createBitmap(image.width, image.height)
            bitmap.copyPixelsFromBuffer(pixels)
            return Still(bitmap, outline, image.imageInfo.rotationDegrees, isMirrored, isWhole = false)
        }

        /** The part of an image around its code, upright, with as much on every side as the code is large. */
        fun around(image: Bitmap, outline: Outline, orientation: Orientation): Still {
            val (xs: List<Float>, ys: List<Float>) =
                outline.corners.withIndex().partition { it.index % 2 == 0 }.let { (x, y) -> x.map { it.value } to y.map { it.value } }
            val margin: Float = maxOf(xs.max() - xs.min(), ys.max() - ys.min()) * if (xs.size > 4) 0.1f else 1f
            val left: Int = (xs.min() - margin).toInt().coerceIn(0, image.width - 1)
            val top: Int = (ys.min() - margin).toInt().coerceIn(0, image.height - 1)
            val width: Int = (xs.max() + margin).toInt().coerceIn(left + 1, image.width) - left
            val height: Int = (ys.max() + margin).toInt().coerceIn(top + 1, image.height) - top

            val scale: Float = minOf(1f, LONGEST_SIDE / maxOf(width, height))
            val upright = Matrix().apply {
                setScale(if (orientation.isFlipped) -scale else scale, scale)
                postRotate(orientation.degrees.toFloat())
            }
            val part: Bitmap = Bitmap.createBitmap(image, left, top, width, height, upright, true)
            // The bitmap begins where the turned part does.
            val area = RectF(0f, 0f, width.toFloat(), height.toFloat()).also(upright::mapRect)
            val corners = FloatArray(outline.corners.size) { outline.corners[it] - if (it % 2 == 0) left else top }
            upright.mapPoints(corners)
            for (i in corners.indices) corners[i] -= if (i % 2 == 0) area.left else area.top
            return Still(part, Outline(corners, part.width, part.height), rotation = 0, isMirrored = false, isWhole = true)
        }
    }
}

/** A still where the picture of the camera was, or above the result, if all of it is to be seen. */
@Composable
fun StillView(still: Still, selected: Int?, modifier: Modifier = Modifier) {
    val image = remember(still) { still.bitmap.asImageBitmap() }
    val color: Color = MaterialTheme.colorScheme.primary
    val groups = remember(still) {
        val corners = still.outline.corners
        List(corners.size / 2) { Offset(corners[it * 2], corners[it * 2 + 1]) }.chunked(4)
    }
    val multiple = groups.size > 1
    // Crop in the coordinates of the original bitmap, before rotation or mirroring.
    val area = remember(still, selected) {
        val whole = RectF(0f, 0f, image.width.toFloat(), image.height.toFloat())
        if (multiple && selected != null) {
            val points = groups[selected]
            val crop = RectF(points.minOf { it.x }, points.minOf { it.y }, points.maxOf { it.x }, points.maxOf { it.y })
            val margin = maxOf(crop.width(), crop.height()) * 0.18f
            crop.inset(-margin, -margin)
            if (crop.intersect(whole)) crop else whole
        } else {
            whole
        }
    }
    val badge = remember { Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER } }
    val onColor = MaterialTheme.colorScheme.onPrimary
    Canvas(if (multiple) modifier.fillMaxSize().statusBarsPadding() else modifier.fillMaxSize()) {
        val isTurned: Boolean = still.rotation % 180 != 0
        val width: Float = if (isTurned) area.height() else area.width()
        val height: Float = if (isTurned) area.width() else area.height()
        // The result covers about the lower half of high windows.
        val room: Float = when {
            multiple -> size.height * if (selected == null) 0.43f else 0.5f
            still.isWhole && size.height > size.width -> size.height * 0.6f
            else -> size.height
        }
        val (across: Float, down: Float) = size.width / width to room / height
        val scale: Float = if (still.isWhole || multiple) minOf(across, down) else maxOf(across, down)
        withTransform({
            translate(center.x, room / 2f)
            scale(if (still.isMirrored) -scale else scale, scale, Offset.Zero)
            rotate(still.rotation.toFloat(), Offset.Zero)
            translate(-area.centerX(), -area.centerY())
            clipRect(area.left, area.top, area.right, area.bottom)
        }) {
            drawImage(image)
            groups.forEachIndexed { index, points ->
                if (selected != null && index != selected) return@forEachIndexed
                drawOutline(points, color, 1f, scale)
                if (multiple && selected == null) {
                    val at = points.reduce(Offset::plus) / 4f
                    // Undo the rotation and reflection for the number only.
                    withTransform({
                        rotate(-still.rotation.toFloat(), at)
                        scale(if (still.isMirrored) -1f / scale else 1f / scale, 1f / scale, at)
                    }) {
                        drawCircle(color, 16.dp.toPx(), at)
                        badge.textSize = 17.dp.toPx()
                        badge.color = onColor.toArgb()
                        val baseline = at.y - (badge.descent() + badge.ascent()) / 2
                        drawContext.canvas.nativeCanvas.drawText((index + 1).toString(), at.x, baseline, badge)
                    }
                }
            }
        }
    }
}
