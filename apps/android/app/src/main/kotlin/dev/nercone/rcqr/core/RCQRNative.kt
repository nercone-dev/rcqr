package dev.nercone.rcqr.core

import android.graphics.Bitmap
import java.nio.ByteBuffer

/**
 * The methods of the Rust library (crates/rcqr-jni), which finds them by the
 * names of this object and of its functions. [RCQR] is easier to use.
 */
internal object RCQRNative {
    init {
        System.loadLibrary("rcqr_jni")
        prepare()
    }

    /** Has to come before the others. */
    private external fun prepare()

    external fun presetPalette(preset: Int): ByteArray

    external fun checkPalette(palette: ByteArray): Int

    external fun symbolColors(text: ByteArray, palette: ByteArray, level: Int): ByteArray?

    external fun symbolSvg(text: ByteArray, palette: ByteArray, level: Int): ByteArray?

    external fun symbolPng(text: ByteArray, palette: ByteArray, level: Int, side: Int): ByteArray?

    external fun read(pixels: ByteBuffer, width: Int, height: Int, stride: Int): Array<Reading>

    external fun newTracker(): Long

    external fun freeTracker(tracker: Long)

    external fun track(tracker: Long, pixels: ByteBuffer, width: Int, height: Int, stride: Int): Array<Reading>

    external fun readBitmap(bitmap: Bitmap): Array<Reading>
}
