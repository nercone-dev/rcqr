package dev.nercone.rcqr.ui.scan

import dev.nercone.rcqr.core.Reading

/**
 * Remembers which codes the camera sees, so that each is news only once: again
 * after it was out of sight.
 *
 * Times are in milliseconds of any clock that does not jump.
 */
class Sightings {
    private class Sighting(val content: ByteArray, var until: Long)

    private val known: MutableList<Sighting> = mutableListOf()

    /** Whether the content of a code that is seen now is news. */
    @Synchronized
    fun see(content: ByteArray, now: Long): Boolean {
        known.removeAll { it.until < now }
        val old: Sighting? = known.firstOrNull { it.content.contentEquals(content) }
        if (old == null) {
            known += Sighting(content, now + OUT_OF_SIGHT)
            return true
        }
        old.until = maxOf(old.until, now + OUT_OF_SIGHT)
        return false
    }

    /** Record the whole frame even if the first code is new. */
    @Synchronized
    fun seeAll(readings: List<Reading>, now: Long): Boolean {
        var news = false
        for (reading in readings) if (see(reading.data, now)) news = true
        return news
    }

    /** The camera stops. What it sees now stays known until it has seen something again. */
    @Synchronized
    fun pause(now: Long) {
        known.removeAll { it.until < now }
        for (sighting in known) sighting.until = Long.MAX_VALUE
    }

    /** Takes a code for known when the camera starts the next time. */
    @Synchronized
    fun ignore(content: ByteArray) {
        known.removeAll { it.content.contentEquals(content) }
        known += Sighting(content, Long.MAX_VALUE)
    }

    /** The camera starts, and gets some seconds to see what it saw before. */
    @Synchronized
    fun resume(now: Long) {
        for (sighting in known) sighting.until = now + PAUSE
    }

    /** Everything is news again. */
    @Synchronized
    fun forget() {
        known.clear()
    }

    companion object {
        /** A code that was not read for so long is gone. A few frames without it can just be blurred. */
        const val OUT_OF_SIGHT: Long = 600

        /** Enough for the camera to start and find its focus. */
        const val PAUSE: Long = 3_000
    }
}
