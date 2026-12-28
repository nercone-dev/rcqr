package dev.nercone.rcqr.core

import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable

/** A color as hue in degrees (0 to 360), and saturation and brightness from 0 to 1. */
@Serializable
data class HSV(val hue: Float, val saturation: Float, val brightness: Float) {
    fun toRGB(): RGB {
        val chroma: Float = brightness * saturation
        val sector: Float = (hue % 360f) / 60f
        val second: Float = chroma * (1f - abs(sector % 2f - 1f))
        val (red: Float, green: Float, blue: Float) = when (sector.toInt()) {
            0 -> Triple(chroma, second, 0f)
            1 -> Triple(second, chroma, 0f)
            2 -> Triple(0f, chroma, second)
            3 -> Triple(0f, second, chroma)
            4 -> Triple(second, 0f, chroma)
            else -> Triple(chroma, 0f, second)
        }
        val least: Float = brightness - chroma
        fun channel(value: Float): Int = ((value + least) * 255f).roundToInt().coerceIn(0, 255)
        return RGB(channel(red), channel(green), channel(blue))
    }

    companion object {
        /** Grays have no hue, and black has no saturation: these are 0 then. */
        fun of(color: RGB): HSV {
            val most: Int = maxOf(color.red, color.green, color.blue)
            val span: Float = (most - minOf(color.red, color.green, color.blue)).toFloat()
            val sector: Float = when {
                span == 0f -> 0f
                most == color.red -> ((color.green - color.blue) / span + 6f) % 6f
                most == color.green -> (color.blue - color.red) / span + 2f
                else -> (color.red - color.green) / span + 4f
            }
            return HSV(sector * 60f, if (most == 0) 0f else span / most, most / 255f)
        }
    }
}
