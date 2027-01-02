package dev.nercone.rcqr.ui.scan

import android.app.ActivityManager
import android.content.ContentResolver
import android.content.Context
import android.content.res.AssetFileDescriptor
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorSpace
import android.net.Uri
import android.os.CancellationSignal
import androidx.core.graphics.createBitmap
import androidx.exifinterface.media.ExifInterface
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.data.ProviderCalls
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** A code that was read in an image, and the part of the image around it. */
class Photo(val readings: List<Reading>, val still: Still)

/**
 * Reads codes in photos and other images.
 *
 * How a photo is turned (its EXIF orientation) only matters for showing it,
 * since symbols are read in any orientation, mirrored ones included.
 */
class PhotoReader(
    private val context: Context,
    private val resolver: ContentResolver = context.contentResolver,
) {
    /** `null` if there is no code that can be read. Throws [IOException] if the image cannot be opened. */
    suspend fun read(photo: Uri): Photo? =
        try {
            find(load(photo))
        } catch (error: IOException) {
            // What was given up fails in some way, which is of no interest.
            currentCoroutineContext().ensureActive()
            throw error
        }

    /** Reading cannot be interrupted, and two images at once would take more memory than was reckoned with. */
    private val turn = Mutex()

    private suspend fun find(bytes: ByteArray): Photo? = turn.withLock {
        withContext(Dispatchers.Default) {
            try {
                ProviderCalls.run {
                    val image: Bitmap = decode(bytes)
                    // White is the paper that most codes are made for. White codes need another one.
                    val papers: List<Int?> = if (image.hasAlpha()) listOf(Color.WHITE, Color.BLACK) else listOf(null)
                    papers.firstNotNullOfOrNull { paper ->
                        ensureActive()
                        val shown: Bitmap = if (paper == null) image else onPaper(image, paper)
                        val readings = RCQR.readAll(shown)
                        if (readings.isEmpty()) null else {
                            val outline = Outline.of(readings, shown.width, shown.height)
                            Photo(readings, Still.around(shown, outline, orientation(bytes)))
                        }
                    }
                }
            } catch (error: OutOfMemoryError) {
                throw IOException(error)
            }
        }
    }

    /** The whole image, which another application may have to fetch first. Ends soon if it is given up. */
    private suspend fun load(photo: Uri): ByteArray = withContext(Dispatchers.IO) {
        val signal = CancellationSignal()
        val asking: Job = onEnd { signal.cancel() }
        try {
            ProviderCalls.run {
                val file: AssetFileDescriptor = resolver.openAssetFileDescriptor(photo, "r", signal)
                    ?: throw IOException("The image cannot be opened")
                file.createInputStream().use { stream ->
                    val reading: Job = onEnd { stream.close() }
                    try {
                        readAll(stream)
                    } finally {
                        reading.cancel()
                    }
                }
            }
        } catch (error: OutOfMemoryError) {
            throw IOException(error)
        } finally {
            asking.cancel()
        }
    }

    private fun CoroutineScope.readAll(stream: InputStream): ByteArray {
        val bytes = ByteArrayOutputStream()
        val buffer = ByteArray(1 shl 16)
        while (true) {
            ensureActive()
            val count: Int = stream.read(buffer)
            if (count < 0) return bytes.toByteArray()
            if (bytes.size() + count > MOST_BYTES) throw IOException("The file is too large")
            bytes.write(buffer, 0, count)
        }
    }

    /**
     * Calls `end` as soon as the work is given up, also while its thread waits
     * for something. Has to be cancelled when that is over, which calls it, too.
     */
    private fun CoroutineScope.onEnd(end: () -> Unit): Job =
        launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                awaitCancellation()
            } finally {
                try {
                    end()
                } catch (_: IOException) {
                    // Nobody waits for it any more.
                }
            }
        }

    private fun decode(bytes: ByteArray): Bitmap {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        options.inJustDecodeBounds = false
        options.inSampleSize = sampleSize(options.outWidth, options.outHeight, pixelLimit(freeMemory()))
        options.inPreferredConfig = Bitmap.Config.ARGB_8888
        options.inPreferredColorSpace = ColorSpace.get(ColorSpace.Named.SRGB)
        val image: Bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
            ?: throw IOException("Not an image")
        return if (image.config == Bitmap.Config.ARGB_8888) image else onPaper(image, Color.WHITE)
    }

    private fun freeMemory(): Long {
        val memory = ActivityManager.MemoryInfo()
        context.getSystemService(ActivityManager::class.java).getMemoryInfo(memory)
        return memory.availMem
    }

    private fun onPaper(image: Bitmap, color: Int): Bitmap {
        val paper: Bitmap = createBitmap(image.width, image.height)
        Canvas(paper).apply {
            drawColor(color)
            drawBitmap(image, 0f, 0f, null)
        }
        paper.setHasAlpha(false)
        return paper
    }

    private fun orientation(bytes: ByteArray): Orientation =
        try {
            val information = ExifInterface(ByteArrayInputStream(bytes))
            Orientation(information.isFlipped, information.rotationDegrees)
        } catch (_: IOException) {
            Orientation(isFlipped = false, degrees = 0)
        }

    companion object {
        /** More hardly help. Counted in all, as codes in long screenshots would become too small otherwise. */
        private const val MOST_PIXELS = 32_000_000L

        /** No usual image of so many pixels has more bytes, and some sources never end. */
        private const val MOST_BYTES = 1 shl 27

        /** An old device can read so many, too. */
        private const val FEWEST_PIXELS = 4_000_000L

        /** Reading takes about 16 bytes per pixel. Half of the free memory is left to others. */
        private const val BYTES_PER_PIXEL = 32

        /** How many pixels are read at once with so many bytes of free memory. */
        fun pixelLimit(freeMemory: Long): Long =
            (freeMemory / BYTES_PER_PIXEL).coerceIn(FEWEST_PIXELS, MOST_PIXELS)

        /** The power of two by which the sides of an image are divided so that it has at most `limit` pixels. */
        fun sampleSize(width: Int, height: Int, limit: Long): Int {
            var size = 1
            while ((width / size).toLong() * (height / size) > limit) size *= 2
            return size
        }
    }
}
