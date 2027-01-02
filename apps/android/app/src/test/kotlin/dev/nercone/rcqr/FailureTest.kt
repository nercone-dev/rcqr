package dev.nercone.rcqr

import dev.nercone.rcqr.data.NewerLibraryException
import dev.nercone.rcqr.data.ProviderCalls
import dev.nercone.rcqr.data.UnreadableLibraryException
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.SaveProblem
import dev.nercone.rcqr.ui.scan.PermissionAnswer
import java.io.IOException
import java.util.concurrent.CancellationException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class FailureTest {
    @Test
    fun failuresOfProvidersAreFailuresOfFiles() {
        assertEquals(1, ProviderCalls.run { 1 })
        for (failure in listOf(
            IllegalStateException(), IllegalArgumentException(), UnsupportedOperationException(), SecurityException(),
        )) {
            assertSame(failure, assertThrows(IOException::class.java) { ProviderCalls.run { throw failure } }.cause)
        }
        assertThrows(CancellationException::class.java) { ProviderCalls.run { throw CancellationException() } }
    }

    @Test
    fun whatFailsHalfwayIsTakenBack() {
        var undone = 0
        assertEquals("done", ProviderCalls.runOrUndo({ undone++ }) { "done" })
        assertEquals(0, undone)
        for (failure in listOf(IllegalStateException(), IOException(), CancellationException(), OutOfMemoryError())) {
            assertThrows(Throwable::class.java) { ProviderCalls.runOrUndo({ undone++ }) { throw failure } }
        }
        assertEquals(4, undone)
        // The first failure is told, not that of taking it back.
        val first = IOException("first")
        val told: IOException = assertThrows(IOException::class.java) {
            ProviderCalls.runOrUndo({ throw SecurityException() }) { throw first }
        }
        assertSame(first, told)
    }

    @Test
    fun theReasonWhyNothingWasSavedIsTold() {
        assertEquals(R.string.saved_newer, SaveProblem.text(NewerLibraryException(2)))
        assertEquals(R.string.saved_unreadable, SaveProblem.text(UnreadableLibraryException(IOException())))
        assertEquals(R.string.save_failed, SaveProblem.text(IOException()))
        // It stays until it was read, unlike what went well.
        for (error in listOf(NewerLibraryException(2), UnreadableLibraryException(IOException()), IOException())) {
            assertTrue(Message(SaveProblem.text(error)).isProblem)
        }
        assertFalse(Message(R.string.save_done).isProblem)
    }

    @Test
    fun onlyFinalRefusalsAreFinal() {
        fun isFinal(granted: Boolean, before: Boolean, after: Boolean, milliseconds: Long): Boolean =
            PermissionAnswer(granted, before, after, milliseconds).isFinal
        assertFalse(isFinal(granted = true, before = false, after = false, milliseconds = 10))
        // Refused for the first time.
        assertFalse(isFinal(granted = false, before = false, after = true, milliseconds = 2_000))
        // Closed without an answer.
        assertFalse(isFinal(granted = false, before = false, after = false, milliseconds = 2_000))
        assertFalse(isFinal(granted = false, before = true, after = true, milliseconds = 2_000))
        // Refused for the second time, and refused by the system without a question.
        assertTrue(isFinal(granted = false, before = true, after = false, milliseconds = 2_000))
        assertTrue(isFinal(granted = false, before = false, after = false, milliseconds = 50))
    }
}
