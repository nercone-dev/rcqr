package dev.nercone.rcqr.core

import android.graphics.Bitmap
import java.nio.ByteBuffer

/**
 * Makes and reads RCQRs. Everything here computes for milliseconds, up to some
 * hundred for large images, and does not belong on the main thread.
 */
object RCQR {
    /** The width of the margin around a symbol, in modules. */
    const val QUIET_ZONE: Int = 4

    fun readability(palette: Palette): Readability =
        Readability.entries[RCQRNative.checkPalette(palette.toBytes())]

    /** The colors of the modules, without the margin; `null` if the text does not fit in a symbol. */
    fun colors(text: String, palette: Palette, level: ErrorCorrection): SymbolColors? =
        RCQRNative.symbolColors(text.toByteArray(), palette.toBytes(), level.ordinal)?.let(SymbolColors::of)

    /** An SVG image; `null` if the text does not fit in a symbol. */
    fun svg(text: String, palette: Palette, level: ErrorCorrection): ByteArray? =
        RCQRNative.symbolSvg(text.toByteArray(), palette.toBytes(), level.ordinal)

    /** A PNG image at least `side` pixels wide; `null` if the text does not fit in a symbol. */
    fun png(text: String, palette: Palette, level: ErrorCorrection, side: Int): ByteArray? =
        RCQRNative.symbolPng(text.toByteArray(), palette.toBytes(), level.ordinal, side)

    /**
     * Reads the RCQR or ordinary QR code in an image; `null` if there is none that can be read.
     *
     * @param pixels a direct buffer of RGBA from its position to its limit, whose opacity is not looked at. It must not change meanwhile.
     * @param stride how many bytes apart the rows begin.
     */
    fun read(pixels: ByteBuffer, width: Int, height: Int, stride: Int): Reading? =
        readAll(pixels, width, height, stride).firstOrNull()

    fun readAll(pixels: ByteBuffer, width: Int, height: Int, stride: Int): List<Reading> {
        require(pixels.isDirect) { "The buffer is not direct" }
        return RCQRNative.read(pixels.slice(), width, height, stride).asList()
    }

    /** The same for a bitmap of the kind `ARGB_8888`, whose pixels need not be copied. */
    fun read(bitmap: Bitmap): Reading? = readAll(bitmap).firstOrNull()

    fun readAll(bitmap: Bitmap): List<Reading> = RCQRNative.readBitmap(bitmap).asList()
}
