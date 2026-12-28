package dev.nercone.rcqr.core

/** The color of each module of a symbol, as Android packs colors, row by row. */
class SymbolColors(val size: Int, val pixels: IntArray) {
    companion object {
        /** From three bytes for each module of a square. */
        fun of(bytes: ByteArray): SymbolColors {
            val pixels = IntArray(bytes.size / 3) { i ->
                fun channel(offset: Int): Int = bytes[i * 3 + offset].toInt() and 0xFF
                0xFF shl 24 or (channel(0) shl 16) or (channel(1) shl 8) or channel(2)
            }
            var size = 0
            while (size * size < pixels.size) size++
            require(size * size == pixels.size) { "Not a square" }
            return SymbolColors(size, pixels)
        }
    }
}
