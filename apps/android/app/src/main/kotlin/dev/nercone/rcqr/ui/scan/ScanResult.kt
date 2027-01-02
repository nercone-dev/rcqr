package dev.nercone.rcqr.ui.scan

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.nercone.rcqr.core.Reading

/**
 * What was read, as the result sheet shows it.
 *
 * @param chosen the place of the code that was chosen already, if there are several.
 */
class ScanResult(val readings: List<Reading>, val still: Still, chosen: Int? = null) {
    var isAnnounced: Boolean = false
    var selected: Int? by mutableStateOf(if (readings.size == 1) 0 else chosen?.takeIf { it in readings.indices })
        private set

    fun select(index: Int?) {
        if (index == null || index in readings.indices) selected = index
    }
}
