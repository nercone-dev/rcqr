package dev.nercone.rcqr.ui.scan

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.nercone.rcqr.core.Reading

/** What was read, as the result sheet shows it. */
class ScanResult(val readings: List<Reading>, val still: Still) {
    var isAnnounced: Boolean = false
    var selected: Int? by mutableStateOf(if (readings.size == 1) 0 else null)
        private set

    fun select(index: Int?) {
        if (index == null || index in readings.indices) selected = index
    }
}
