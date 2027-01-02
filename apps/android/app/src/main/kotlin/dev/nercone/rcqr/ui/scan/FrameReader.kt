package dev.nercone.rcqr.ui.scan

import android.os.SystemClock
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.core.Tracker

/** What a frame of the camera shows. */
class Frame(
    val readings: List<Reading>,
    val width: Int,
    val height: Int,
    /** The frame itself, if it was asked for. */
    val still: Still?,
)

/**
 * Reads the frames of one run of the camera.
 *
 * Codes in sight are followed in every frame. While there are none, not more
 * frames are read than help, which saves the battery.
 *
 * @param onFrame is called on the thread that reads.
 */
class FrameReader(private val onFrame: (FrameReader, Frame) -> Unit) : ImageAnalysis.Analyzer, AutoCloseable {
    private val tracker = Tracker()

    /** When a frame was read last, if it showed no code. */
    private var idle: Long? = null

    @Volatile
    private var isStillWanted: Boolean = false

    /** The side of the device that the camera is on. */
    @Volatile
    var facing: Int = CameraSelector.LENS_FACING_BACK

    /** Asks for the picture of the next frame, which takes too long for every one. */
    fun requestStill() {
        isStillWanted = true
    }

    override fun analyze(image: ImageProxy) {
        image.use {
            val now: Long = SystemClock.elapsedRealtime()
            if (!isStillWanted && idle?.let { last -> now - last < INTERVAL } == true) return
            val frame: Frame = try {
                read(it)
            } catch (_: RuntimeException) {
                // The next frame may be fine.
                return
            } catch (_: OutOfMemoryError) {
                // That of the picture, which is asked for again.
                return
            }
            idle = if (frame.readings.isEmpty()) now else null
            onFrame(this, frame)
        }
    }

    private fun read(image: ImageProxy): Frame {
        val plane: ImageProxy.PlaneProxy = image.planes[0]
        val readings: List<Reading> = tracker.update(plane.buffer, image.width, image.height, plane.rowStride)
        if (!isStillWanted) return Frame(readings, image.width, image.height, still = null)
        val outline = Outline.of(readings, image.width, image.height)
        val still = Still.of(image, outline, isMirrored = facing == CameraSelector.LENS_FACING_FRONT)
        isStillWanted = false
        return Frame(readings, image.width, image.height, still)
    }

    /** Frames that still come are left out. */
    override fun close() = tracker.close()

    private companion object {
        const val INTERVAL = 60L
    }
}
