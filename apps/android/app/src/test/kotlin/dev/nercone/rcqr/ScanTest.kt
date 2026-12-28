package dev.nercone.rcqr

import androidx.camera.core.CameraState
import dev.nercone.rcqr.ui.scan.CameraProblem
import dev.nercone.rcqr.ui.scan.Outline
import dev.nercone.rcqr.ui.scan.PhotoReader
import dev.nercone.rcqr.ui.scan.Sightings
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
        assertEquals(10_000_000L, PhotoReader.pixelLimit(320_000_000))
        assertEquals(4_000_000L, PhotoReader.pixelLimit(0))
    }

    @Test
    fun codesAreNewsOnceUntilTheyWereOutOfSight() {
        val sightings = Sightings()
        val (a: ByteArray, b: ByteArray) = listOf(byteArrayOf(1), byteArrayOf(2))
        assertTrue(sightings.see(a, 0))
        for (time in 100L..5_000L step 100) assertFalse(sightings.see(a.clone(), time))
        // A blurred frame or two.
        assertFalse(sightings.see(a, 5_500))
        assertTrue(sightings.see(a, 6_200))
        // Two codes in sight that are read by turns.
        assertTrue(sightings.see(b, 6_300))
        for (time in 6_400L..8_000L step 200) {
            assertFalse(sightings.see(a, time))
            assertFalse(sightings.see(b, time + 100))
        }
        sightings.forget()
        assertTrue(sightings.see(a, 8_200))
    }

    @Test
    fun closedResultsStayClosedWhileTheCameraStarts() {
        val sightings = Sightings()
        val code: ByteArray = byteArrayOf(1)
        assertTrue(sightings.see(code, 0))
        sightings.pause(100)
        sightings.ignore(code)
        // However long the result was looked at.
        sightings.resume(60_000)
        assertFalse(sightings.see(code, 62_500))
        for (time in 62_600L..70_000L step 500) assertFalse(sightings.see(code, time))
        assertTrue(sightings.see(code, 71_000))
        // Another code is news at once, and the first one after it was out of sight.
        sightings.pause(71_100)
        sightings.resume(72_000)
        assertTrue(sightings.see(byteArrayOf(2), 72_100))
        assertTrue(sightings.see(code, 75_100))
    }

    @Test
    fun codesInSightAreKnownAfterAnImageWasChosen() {
        val sightings = Sightings()
        val (seen: ByteArray, gone: ByteArray) = listOf(byteArrayOf(1), byteArrayOf(2))
        assertTrue(sightings.see(gone, 0))
        assertTrue(sightings.see(seen, 2_000))
        sightings.pause(2_100)
        sightings.resume(30_000)
        assertFalse(sightings.see(seen, 31_000))
        assertTrue(sightings.see(gone, 31_100))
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
