package dev.nercone.rcqr.ui.scan

import dev.nercone.rcqr.core.Reading

/** A code that the camera sees, or saw a moment ago. */
class LiveCode(
    val id: Long,
    /** What was read last, with the corners in that frame. */
    val reading: Reading,
    /** Whether it is where its corners are. */
    val isVisible: Boolean,
)

/**
 * The codes that the camera sees, in the order in which they came.
 *
 * One that is not read for a moment, as in a blurred frame, stays for a while: a
 * list of them would otherwise move under the finger of somebody who is about to
 * choose.
 *
 * Times are in milliseconds of any clock that does not jump.
 */
class CodesInSight {
    private class Sighting(val id: Long, var reading: Reading, var seen: Long, var until: Long, var isVisible: Boolean = true) {
        /** Whether a tracker takes what it read now for the same code. */
        fun isOf(reading: Reading): Boolean = this.reading.id == reading.id && this.reading.data.contentEquals(reading.data)
    }

    private val known: MutableList<Sighting> = mutableListOf()
    private var next: Long = 0

    val codes: List<LiveCode> get() = known.map { LiveCode(it.id, it.reading, it.isVisible) }

    /** Takes what a tracker saw in a frame, and tells whether any of it is news. */
    fun see(readings: List<Reading>, now: Long): Boolean {
        known.removeAll { it.until < now }
        var isNew = false
        for (reading in readings) {
            val old: Sighting? = known.firstOrNull { it.isOf(reading) }
                // The tracker forgets a code sooner, and another one counts anew. Copies in sight are others.
                ?: known.firstOrNull { it.reading.data.contentEquals(reading.data) && readings.none(it::isOf) }
            if (old == null) {
                known += Sighting(next++, reading, now, now + MEMORY)
                isNew = true
            } else {
                old.reading = reading
                old.seen = now
                old.until = maxOf(old.until, now + MEMORY)
                old.isVisible = true
            }
        }
        for (code in known) if (now - code.seen > OUTLINE) code.isVisible = false
        return isNew
    }

    /** The camera starts again, and gets some seconds to see what it saw before. */
    fun resume(now: Long) {
        for (code in known) {
            code.isVisible = false
            code.until = now + START
        }
    }

    fun forget() {
        known.clear()
    }

    companion object {
        /** An outline that stays longer than this lags behind its code. */
        const val OUTLINE: Long = 150

        const val MEMORY: Long = 2_000

        /** Enough for the camera to start and find its focus. */
        const val START: Long = 3_000
    }
}
