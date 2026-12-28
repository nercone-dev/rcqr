package dev.nercone.rcqr.core

import kotlinx.serialization.Serializable

/** The colors of a symbol. The layers are given as they are painted at half opacity. */
@Serializable
data class Palette(
    /** The dark modules of the QR code. */
    val front: RGB,
    val background: RGB,
    val red: RGB,
    val green: RGB,
    val blue: RGB,
) {
    val colors: List<RGB>
        get() = listOf(front, background, red, green, blue)

    /** As the Rust library takes it. */
    fun toBytes(): ByteArray =
        colors.flatMap { listOf(it.red, it.green, it.blue) }.map(Int::toByte).toByteArray()

    companion object {
        fun of(colors: List<RGB>): Palette {
            require(colors.size == 5) { "A palette has five colors" }
            return Palette(colors[0], colors[1], colors[2], colors[3], colors[4])
        }

        fun of(bytes: ByteArray): Palette =
            of(bytes.map { it.toInt() and 0xFF }.chunked(3) { (red, green, blue) -> RGB(red, green, blue) })
    }
}
