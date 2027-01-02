package dev.nercone.rcqr

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.net.Uri
import android.os.Debug
import androidx.exifinterface.media.ExifInterface
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.PalettePreset
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.RCQRNative
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.core.Tracker
import dev.nercone.rcqr.core.SymbolColors
import dev.nercone.rcqr.ui.scan.PhotoReader
import dev.nercone.rcqr.ui.scan.Still
import dev.nercone.rcqr.ui.scan.ScanResult
import dev.nercone.rcqr.ui.scan.Orientation
import dev.nercone.rcqr.ui.scan.Outline
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** The Rust library as Android runs it. */
@RunWith(AndroidJUnit4::class)
class RCQRTest {
    private val text = "https://nercone.dev/ 日本語🎨"

    private fun read(bitmap: Bitmap): Reading? {
        val pixels: ByteBuffer = ByteBuffer.allocateDirect(bitmap.rowBytes * bitmap.height)
        bitmap.copyPixelsToBuffer(pixels)
        return RCQR.read(pixels, bitmap.width, bitmap.height, bitmap.rowBytes)
    }

    private fun decode(png: ByteArray): Bitmap = BitmapFactory.decodeByteArray(png, 0, png.size)

    @Test
    fun theWholeFrameCanBeReviewed() {
        val palette = PalettePreset.entries.first().palette
        val code = decode(checkNotNull(RCQR.png("same", palette, ErrorCorrection.M, 180)))
        val pair = Bitmap.createBitmap(code.width * 2, code.height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(pair)
        canvas.drawBitmap(code, 0f, 0f, null)
        canvas.drawBitmap(code, code.width.toFloat(), 0f, null)
        val readings = RCQR.readAll(pair)
        assertEquals(listOf("same", "same"), readings.map { it.text })
        val buffer = ByteBuffer.allocateDirect(pair.rowBytes * pair.height)
        pair.copyPixelsToBuffer(buffer)
        assertEquals(2, RCQR.readAll(buffer, pair.width, pair.height, pair.rowBytes).size)
        val tracker = Tracker()
        repeat(12) {
            val seen = tracker.update(buffer, pair.width, pair.height, pair.rowBytes)
            assertEquals(listOf(0L to "same", 1L to "same"), seen.map { it.id to it.text })
            assertTrue(seen[1].corners[0] - seen[0].corners[0] > code.width / 2)
        }
        tracker.close()
        tracker.close()
        assertThrows(IllegalStateException::class.java) { tracker.update(buffer, pair.width, pair.height, pair.rowBytes) }
        val outline = Outline.of(readings, pair.width, pair.height)
        val result = ScanResult(readings, Still.around(pair, outline, Orientation(false, 90)))
        assertEquals(16, result.still.outline.corners.size)
        assertNull(result.selected)
        result.select(1)
        assertEquals(1, result.selected)
        result.select(null)
        assertNull(result.selected)
    }

    @Test
    fun everyPresetAndLevelIsReadBack() {
        for (preset in PalettePreset.entries) {
            for (level in ErrorCorrection.entries) {
                val image: Bitmap = decode(checkNotNull(RCQR.png(text, preset.palette, level, 500)))
                assertTrue(image.width >= 500 && image.width == image.height)
                val reading: Reading = checkNotNull(read(image)) { "$preset $level" }
                assertEquals(text, reading.text)
                assertArrayEquals(text.toByteArray(), reading.data)
                assertEquals(level, reading.errorCorrection)
                assertTrue(reading.isLayered)
                val colors: SymbolColors = checkNotNull(RCQR.colors(text, preset.palette, level))
                assertEquals(colors.size, reading.version * 4 + 17)
                val module: Float = image.width / (colors.size + 2f * RCQR.QUIET_ZONE)
                val near: Double = module * 4.0
                val far: Double = image.width - near
                assertArrayEquals(doubleArrayOf(near, near, far, near, far, far, near, far), reading.corners, 1.5)
                // The module in the corner belongs to a finder pattern.
                assertEquals(preset.palette.front.argb, colors.pixels[0])
            }
        }
    }

    @Test
    fun imagesAreWhatTheySayTheyAre() {
        val palette: Palette = PalettePreset.LIGHT.palette
        val svg: String = checkNotNull(RCQR.svg(text, palette, ErrorCorrection.M)).decodeToString()
        assertTrue(svg.startsWith("<svg") && "#${palette.background.hex.lowercase()}" in svg)
    }

    @Test
    fun palettesTellWhoCanReadThem() {
        assertEquals(Readability.ALL, RCQR.readability(PalettePreset.DARK.palette))
        assertEquals(Readability.ALL, RCQR.readability(PalettePreset.LIGHT.palette))
        assertEquals(Readability.RCQR_ONLY, RCQR.readability(PalettePreset.VIVID.palette))
        val gray = RGB(128, 128, 128)
        val same = Palette(gray, gray, gray, gray, gray)
        assertEquals(Readability.NONE, RCQR.readability(same))
        assertThrows(RuntimeException::class.java) { RCQR.colors("a", same, ErrorCorrection.M) }
        assertThrows(RuntimeException::class.java) { RCQRNative.checkPalette(ByteArray(14)) }
        assertThrows(RuntimeException::class.java) { RCQRNative.presetPalette(3) }
    }

    @Test
    fun textsThatDoNotFit() {
        val palette: Palette = PalettePreset.DARK.palette
        // The most bytes that version 40 holds at each level (ISO/IEC 18004).
        val limits: Map<ErrorCorrection, Int> = mapOf(
            ErrorCorrection.L to 2953,
            ErrorCorrection.M to 2331,
            ErrorCorrection.Q to 1663,
            ErrorCorrection.H to 1273,
        )
        for ((level, limit) in limits) {
            assertNotNull(RCQR.colors("a".repeat(limit), palette, level))
            assertNull(RCQR.colors("a".repeat(limit + 1), palette, level))
            assertNull(RCQR.colors("a".repeat(70_000), palette, level))
            assertNull(RCQR.svg("a".repeat(limit + 1), palette, level))
            assertNull(RCQR.png("a".repeat(limit + 1), palette, level, 100))
        }
    }

    @Test
    fun imagesWithoutACode() {
        val blank: Bitmap = Bitmap.createBitmap(300, 200, Bitmap.Config.ARGB_8888)
        assertNull(read(blank))
        val pixels: ByteBuffer = ByteBuffer.allocateDirect(100)
        assertThrows(RuntimeException::class.java) { RCQR.read(pixels, 10, 10, 40) }
        assertThrows(RuntimeException::class.java) { RCQR.read(pixels, -1, 1, 4) }
        assertThrows(IllegalArgumentException::class.java) { RCQR.read(ByteBuffer.allocate(400), 10, 10, 40) }
    }

    @Test
    fun bitmapsAreReadInPlace() {
        val image: Bitmap = decode(checkNotNull(RCQR.png(text, PalettePreset.DARK.palette, ErrorCorrection.M, 300)))
        assertEquals(text, RCQR.read(image)?.text)
        assertNull(RCQR.read(Bitmap.createBitmap(50, 50, Bitmap.Config.ARGB_8888)))
        for (config in listOf(Bitmap.Config.RGB_565, Bitmap.Config.RGBA_F16, Bitmap.Config.HARDWARE)) {
            val other: Bitmap = image.copy(config, false)
            assertThrows("$config", RuntimeException::class.java) { RCQR.read(other) }
        }
        image.recycle()
        assertThrows(RuntimeException::class.java) { RCQR.read(image) }
    }

    /** As many frames as a camera gives in minutes leave nothing behind, whether they show a code or not. */
    @Test
    fun manyFramesTakeNoMoreMemory() {
        val (width: Int, height: Int) = 640 to 360
        val random = java.util.Random(1)
        val noise: ByteBuffer = ByteBuffer.allocateDirect(width * height * 4)
        for (y in 0..<height) for (x in 0..<width) {
            val value: Byte = if (random.nextInt(9) < 4) 20 else -20
            noise.putInt((y * width + x) * 4, (value.toInt() and 0xFF) * 0x01010101)
        }
        val image: Bitmap = Bitmap.createScaledBitmap(
            decode(checkNotNull(RCQR.png(text, PalettePreset.DARK.palette, ErrorCorrection.M, 300))), 300, 300, true,
        )
        fun read(count: Int) {
            for (i in 0..<count) {
                if (i % 8 == 0) assertNotNull(RCQR.read(image)) else assertNull(RCQR.read(noise, width, height, width * 4))
            }
        }
        fun files(): Int = checkNotNull(File("/proc/self/fd").list()).size
        fun threads(): Int = checkNotNull(File("/proc/self/task").list()).size
        read(300)
        val (memory: Long, files: Int, threads: Int) = Triple(Debug.getNativeHeapAllocatedSize(), files(), threads())
        read(4_000)
        val grown: Long = Debug.getNativeHeapAllocatedSize() - memory
        assertTrue("$grown bytes more", grown < 8_000_000)
        assertTrue("${files()} files after $files", files() <= files + 5)
        assertTrue("${threads()} threads after $threads", threads() <= threads + 5)
    }

    @Test
    fun photosInAnyOrientation() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val reader = PhotoReader(context)
        val file: File = context.cacheDir.resolve("photo")
        val image: Bitmap = decode(checkNotNull(RCQR.png(text, PalettePreset.DARK.palette, ErrorCorrection.M, 700)))
        for (degrees in listOf(0f, 90f, 180f, 270f)) {
            for (mirror in listOf(1f, -1f)) {
                val turn = Matrix().apply {
                    setRotate(degrees)
                    postScale(mirror, 1f)
                }
                val turned: Bitmap = Bitmap.createBitmap(image, 0, 0, image.width, image.height, turn, true)
                file.outputStream().use { turned.compress(Bitmap.CompressFormat.JPEG, 80, it) }
                assertEquals("$degrees $mirror", text, reader.read(Uri.fromFile(file))?.readings?.single()?.text)
            }
        }
        // Dark on nothing, for which white paper is right, and light on nothing, which needs black.
        val front: Int = PalettePreset.DARK.palette.front.argb
        for (ink in listOf(0xFF000000.toInt(), 0xFFFFFFFF.toInt())) {
            val clear: Bitmap = image.copy(Bitmap.Config.ARGB_8888, true).apply { setHasAlpha(true) }
            val pixels = IntArray(clear.width * clear.height)
            clear.getPixels(pixels, 0, clear.width, 0, 0, clear.width, clear.height)
            for (i in pixels.indices) pixels[i] = if (pixels[i] == front) ink else 0
            clear.setPixels(pixels, 0, clear.width, 0, 0, clear.width, clear.height)
            file.outputStream().use { clear.compress(Bitmap.CompressFormat.PNG, 100, it) }
            val reading: Reading = checkNotNull(reader.read(Uri.fromFile(file))) { "$ink" }.readings.single()
            assertEquals(text, reading.text)
            assertTrue(!reading.isLayered)
        }

        file.writeText("no image")
        assertThrows(IOException::class.java) { runBlocking { reader.read(Uri.fromFile(file)) } }
        file.delete()
        assertThrows(IOException::class.java) { runBlocking { reader.read(Uri.fromFile(file)) } }
        Unit
    }

    /** However a camera stored a photo, the picture behind the result is upright, with the outline around the code. */
    @Test
    fun picturesBehindTheResultAreUpright() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val file: File = context.cacheDir.resolve("turned.jpg")
        val code: Bitmap = decode(checkNotNull(RCQR.png(text, PalettePreset.LIGHT.palette, ErrorCorrection.M, 500)))
        val upright: Bitmap = Bitmap.createBitmap(3000, 2000, Bitmap.Config.ARGB_8888).apply {
            eraseColor(0xFFAAAAAA.toInt())
            Canvas(this).drawBitmap(code, 1800f, 300f, null)
        }
        // Each orientation of EXIF with what turns an upright image into the one that is stored.
        val stored: Map<Int, Pair<Boolean, Float>> = mapOf(
            ExifInterface.ORIENTATION_NORMAL to (false to 0f),
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL to (true to 0f),
            ExifInterface.ORIENTATION_ROTATE_180 to (false to 180f),
            ExifInterface.ORIENTATION_FLIP_VERTICAL to (true to 180f),
            ExifInterface.ORIENTATION_TRANSPOSE to (true to 270f),
            ExifInterface.ORIENTATION_ROTATE_90 to (false to 270f),
            ExifInterface.ORIENTATION_TRANSVERSE to (true to 90f),
            ExifInterface.ORIENTATION_ROTATE_270 to (false to 90f),
        )
        for ((orientation, change) in stored) {
            val (isFlipped: Boolean, degrees: Float) = change
            val turn = Matrix().apply {
                setScale(if (isFlipped) -1f else 1f, 1f)
                postRotate(degrees)
            }
            val image: Bitmap = Bitmap.createBitmap(upright, 0, 0, upright.width, upright.height, turn, true)
            file.outputStream().use { image.compress(Bitmap.CompressFormat.JPEG, 90, it) }
            ExifInterface(file).apply {
                setAttribute(ExifInterface.TAG_ORIENTATION, "$orientation")
                saveAttributes()
            }
            val still: Still = checkNotNull(PhotoReader(context).read(Uri.fromFile(file))) { "$orientation" }.still
            // At most the code and as much around it, and no larger than needed.
            assertTrue(maxOf(still.bitmap.width, still.bitmap.height) <= 1281)
            val (left: Float, top: Float, right: Float) = still.outline.corners
            val rightTop: Float = still.outline.corners[3]
            val (bottomRight: Float, bottom: Float) = still.outline.corners.drop(4)
            assertEquals("$orientation", top, rightTop, 3f)
            assertEquals("$orientation", right, bottomRight, 3f)
            assertTrue("$orientation", right - left > 200 && bottom - top > 200)
            // The first module is dark, and what is beyond it is the background.
            val inside: Int = still.bitmap.getPixel(left.toInt() + 4, top.toInt() + 4)
            val outside: Int = still.bitmap.getPixel(left.toInt() - 6, top.toInt() - 6)
            assertTrue("$orientation", Color.luminance(inside) < 0.1f && Color.luminance(outside) > 0.8f)
        }
        file.delete()
        Unit
    }
}
