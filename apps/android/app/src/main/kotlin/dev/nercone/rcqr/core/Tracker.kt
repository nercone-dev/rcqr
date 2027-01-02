package dev.nercone.rcqr.core

import java.nio.ByteBuffer
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * Follows the symbols in images that come one after another, as from a camera.
 *
 * The whole image is only searched from time to time. In between, each symbol
 * is read where it is expected, which takes a fraction of the time. Has to be
 * closed when it is not needed any more.
 */
class Tracker : AutoCloseable {
    private val lock = ReentrantLock()

    /** 0 before the first image, and once it is freed. Only used under the lock. */
    private var native: Long = 0

    @Volatile
    private var isClosed: Boolean = false

    /** The symbols in the next image, which is given as to [RCQR.readAll]. Those that came first are before the others. */
    fun update(pixels: ByteBuffer, width: Int, height: Int, stride: Int): List<Reading> {
        require(pixels.isDirect) { "The buffer is not direct" }
        try {
            return lock.withLock {
                check(!isClosed) { "The tracker is closed" }
                if (native == 0L) native = RCQRNative.newTracker()
                RCQRNative.track(native, pixels.slice(), width, height, stride).asList()
            }
        } finally {
            if (isClosed) free()
        }
    }

    /** Waits for nothing: if an image is being read, the tracker is freed after that. */
    override fun close() {
        isClosed = true
        free()
    }

    private fun free() {
        // Whoever holds the lock does the same when it is done.
        if (!lock.tryLock()) return
        try {
            if (native != 0L) RCQRNative.freeTracker(native)
            native = 0
        } finally {
            lock.unlock()
        }
    }
}
