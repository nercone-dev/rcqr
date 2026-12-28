package dev.nercone.rcqr.ui.scan

import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Reading

/** What was read, as the result sheet shows it. */
class ScanResult(reading: Reading) {
    /** Whether the person felt that it is there. */
    var isAnnounced: Boolean = false

    /** `null` if the bytes are no text that can be read. */
    val text: String? = reading.text
    val data: ByteArray = reading.data
    val isLayered: Boolean = reading.isLayered
    val restored: Int = reading.restored
    val errorCorrection: ErrorCorrection = reading.errorCorrection

    /** Whether both come from the same code, as far as that can be told. */
    fun isSame(other: ScanResult): Boolean = data.contentEquals(other.data)
}
