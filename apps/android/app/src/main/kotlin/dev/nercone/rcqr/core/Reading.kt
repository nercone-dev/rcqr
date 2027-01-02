package dev.nercone.rcqr.core

/** A symbol that was read in an image. The Rust library calls the constructor. */
class Reading(
    /** The place among the symbols of an image. A [Tracker] gives the same symbol the same number in each image. */
    val id: Long,
    /** `null` if the character set is not supported, or the text invalid in it. */
    val text: String?,
    val data: ByteArray,
    /** Whether the colored layers were read; `false` for an ordinary QR code. */
    val isLayered: Boolean,
    level: Int,
    /** The QR code version, 1 to 40. */
    val version: Int,
    /** The modules whose own color said something else than the corrected symbol has there. */
    val restored: Int,
    /** x and y in pixels of the corners, clockwise from the top left as seen from the symbol. */
    val corners: DoubleArray,
) {
    val errorCorrection: ErrorCorrection = ErrorCorrection.entries[level]
}
