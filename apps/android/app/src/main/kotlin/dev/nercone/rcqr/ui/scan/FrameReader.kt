package dev.nercone.rcqr.ui.scan

import android.os.SystemClock
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.Reading

/** What a frame of the camera shows. */
class Frame(
    val reading: Reading,
    val outline: Outline,
    /** The frame itself, if its code is news. */
    val still: Still?,
)

/**
 * Reads the frames of one run of the camera, but not more of them than help,
 * which saves the battery.
 *
 * @param onFrame is called on the thread that reads, with `null` for a frame without a code.
 */
class FrameReader(
    private val sightings: Sightings,
    private val onFrame: (FrameReader, Frame?) -> Unit,
) : ImageAnalysis.Analyzer {
    private var last: Long = 0

    /** The side of the device that the camera is on. */
    @Volatile
    var facing: Int = CameraSelector.LENS_FACING_BACK

    override fun analyze(image: ImageProxy) {
        image.use {
            val now: Long = SystemClock.elapsedRealtime()
            if (now - last < INTERVAL) return
            last = now
            val frame: Frame? = try {
                read(it, now)
            } catch (_: RuntimeException) {
                // The next frame may be fine.
                null
            }
            onFrame(this, frame)
        }
    }

    private fun read(image: ImageProxy, now: Long): Frame? {
        val plane: ImageProxy.PlaneProxy = image.planes[0]
        val reading: Reading = RCQR.read(plane.buffer, image.width, image.height, plane.rowStride) ?: return null
        val corners = FloatArray(reading.corners.size) { reading.corners[it].toFloat() }
        val outline = Outline(corners, image.width, image.height)
        val isMirrored: Boolean = facing == CameraSelector.LENS_FACING_FRONT
        val still: Still? = if (sightings.see(reading.data, now)) Still.of(image, outline, isMirrored) else null
        return Frame(reading, outline, still)
    }

    private companion object {
        const val INTERVAL = 80L
    }
}
