package dev.nercone.rcqr.data

import java.io.IOException
import java.util.concurrent.CancellationException

/**
 * Calls of content providers, which are other applications, so that whatever
 * goes wrong there comes out here, and others that fail in any way.
 */
object ProviderCalls {
    /** Runs `body`, and turns what it throws into an [IOException], but for the end of a coroutine. */
    @Throws(IOException::class)
    inline fun <T> run(body: () -> T): T =
        try {
            body()
        } catch (error: CancellationException) {
            throw error
        } catch (error: RuntimeException) {
            throw IOException(error)
        }

    /** The same for something that `undo` takes back if it fails or is given up halfway. */
    @Throws(IOException::class)
    inline fun <T> runOrUndo(undo: () -> Unit, body: () -> T): T {
        var isDone = false
        try {
            val result: T = run(body)
            isDone = true
            return result
        } finally {
            // The first failure is the one to tell about.
            if (!isDone) {
                try {
                    undo()
                } catch (_: Exception) {
                    // What is left behind is not worth hiding it.
                }
            }
        }
    }
}
