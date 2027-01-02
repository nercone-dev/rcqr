package dev.nercone.rcqr

import androidx.camera.core.CameraState
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.ui.scan.CameraProblem
import dev.nercone.rcqr.ui.scan.CodesInSight
import dev.nercone.rcqr.ui.scan.Outline
import dev.nercone.rcqr.ui.scan.PhotoReader
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScanTest {
    @Test
    fun outlinesInPicturesOfTheSameShape() {
        val outline = Outline(floatArrayOf(0f, 0f, 1280f, 720f, 640f, 360f), 1280, 720)
        assertArrayEquals(floatArrayOf(0f, 0f, 1920f, 1080f, 960f, 540f), outline.scaledTo(1920, 1080), 0.001f)
    }

    @Test
    fun outlinesInPicturesThatShowMoreAboveAndBelow() {
        // 4:3 against 16:9: the same width, and 120 more rows on both sides.
        val outline = Outline(floatArrayOf(0f, 0f, 1280f, 720f), 1280, 720)
        assertArrayEquals(floatArrayOf(0f, 120f, 1280f, 840f), outline.scaledTo(1280, 960), 0.001f)
        val tall = Outline(floatArrayOf(0f, 60f, 640f, 420f), 640, 480)
        assertArrayEquals(floatArrayOf(0f, 0f, 1280f, 720f), tall.scaledTo(1280, 720), 0.001f)
    }

    @Test
    fun largeImagesAreDividedByTheirPixels() {
        val limit = 32_000_000L
        assertEquals(1, PhotoReader.sampleSize(8_000, 4_000, limit))
        assertEquals(2, PhotoReader.sampleSize(8_000, 4_001, limit))
        assertEquals(4, PhotoReader.sampleSize(16_000, 12_000, limit))
        // Codes in long screenshots keep their size.
        assertEquals(1, PhotoReader.sampleSize(1_080, 29_000, limit))
        assertEquals(1, PhotoReader.sampleSize(-1, -1, limit))
        assertEquals(256, PhotoReader.sampleSize(1_000_000, 1_000_000, limit))
        assertEquals(limit, PhotoReader.pixelLimit(8_000_000_000))
        assertEquals(10_000_000L, PhotoReader.pixelLimit(560_000_000))
        assertEquals(4_000_000L, PhotoReader.pixelLimit(0))
    }

    private fun reading(id: Long, text: String): Reading =
        Reading(id, text, text.toByteArray(), true, 0, 1, 0, DoubleArray(8) { id.toDouble() })

    private val CodesInSight.texts: List<String?> get() = codes.map { it.reading.text }

    @Test
    fun codesKeepTheirPlacesInTheList() {
        val sights = CodesInSight()
        val (a: Reading, b: Reading) = reading(0, "a") to reading(1, "b")
        assertTrue(sights.see(listOf(a), 0))
        // One that comes later stands after the first.
        assertTrue(sights.see(listOf(b, a), 30))
        assertFalse(sights.see(listOf(a, b), 60))
        assertEquals(listOf("a", "b"), sights.texts)
        // A copy beside it is another code.
        assertTrue(sights.see(listOf(a, b, reading(2, "a")), 90))
        assertEquals(listOf("a", "b", "a"), sights.texts)
        assertEquals(3, sights.codes.map { it.id }.toSet().size)
    }

    @Test
    fun codesStayForAMomentButTheirOutlinesDoNot() {
        val sights = CodesInSight()
        val (a: Reading, b: Reading) = reading(0, "a") to reading(1, "b")
        sights.see(listOf(a, b), 0)
        // A blurred frame or two.
        assertFalse(sights.see(listOf(b), CodesInSight.OUTLINE))
        assertEquals(listOf(true, true), sights.codes.map { it.isVisible })
        assertFalse(sights.see(listOf(b), CodesInSight.OUTLINE + 1))
        assertEquals(listOf(false, true), sights.codes.map { it.isVisible })
        val outline: Outline = Outline.ofVisible(sights.codes, 100, 50)!!
        assertEquals(listOf(2), outline.numbers)
        assertEquals(8, outline.corners.size)
        // The tracker has given it another number meanwhile.
        assertFalse(sights.see(listOf(b, reading(7, "a")), CodesInSight.MEMORY))
        assertEquals(listOf("a", "b"), sights.texts)
        assertTrue(sights.codes.all { it.isVisible })
        assertFalse(sights.see(emptyList(), 2 * CodesInSight.MEMORY + 1))
        assertTrue(sights.codes.isEmpty())
        assertNull(Outline.ofVisible(sights.codes, 100, 50))
    }

    @Test
    fun codesGetTimeToBeSeenAgainAfterAPause() {
        val sights = CodesInSight()
        sights.see(listOf(reading(3, "a")), 0)
        // However long a result was looked at.
        sights.resume(60_000)
        assertFalse(sights.see(emptyList(), 60_000 + CodesInSight.START))
        assertEquals(listOf(false), sights.codes.map { it.isVisible })
        // A new tracker counts from the start again, and another code has the old number.
        assertTrue(sights.see(listOf(reading(3, "b"), reading(4, "a")), 60_000 + CodesInSight.START))
        assertEquals(listOf("a", "b"), sights.texts)
        sights.forget()
        assertTrue(sights.see(listOf(reading(4, "a")), 70_000))
    }

    @Test
    fun problemsOfTheCameraAreNamed() {
        assertNull(CameraProblem.of(null as Int?))
        assertNull(CameraProblem.of(CameraState.ERROR_OTHER_RECOVERABLE_ERROR))
        assertEquals(CameraProblem.IN_USE, CameraProblem.of(CameraState.ERROR_CAMERA_IN_USE))
        assertEquals(CameraProblem.IN_USE, CameraProblem.of(CameraState.ERROR_MAX_CAMERAS_IN_USE))
        assertEquals(CameraProblem.DISABLED, CameraProblem.of(CameraState.ERROR_CAMERA_DISABLED))
        assertEquals(CameraProblem.FAILED, CameraProblem.of(CameraState.ERROR_CAMERA_FATAL_ERROR))
        assertEquals(CameraProblem.FAILED, CameraProblem.of(9_999))
    }
}
