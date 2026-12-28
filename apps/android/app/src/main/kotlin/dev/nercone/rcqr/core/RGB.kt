package dev.nercone.rcqr.core

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder

/** A color as red, green and blue, 0 to 255 each. */
@Serializable(with = RGB.Serializer::class)
data class RGB(val red: Int, val green: Int, val blue: Int) {
    init {
        require(red in 0..255 && green in 0..255 && blue in 0..255) { "A color is outside of 0 to 255" }
    }

    /** With an opaque alpha in front, as Android packs colors. */
    val argb: Int
        get() = 0xFF shl 24 or (red shl 16) or (green shl 8) or blue

    /** Six hexadecimal digits. */
    val hex: String
        get() = "%06X".format(java.util.Locale.ROOT, argb and 0xFFFFFF)

    companion object {
        private val HEX = Regex("#?([0-9A-Fa-f]{6})")

        /** The color of six hexadecimal digits, with or without `#`; `null` for anything else. */
        fun parse(text: String): RGB? {
            val digits: String = HEX.matchEntire(text.trim())?.groupValues?.get(1) ?: return null
            val value: Int = digits.toInt(16)
            return RGB(value shr 16, value shr 8 and 0xFF, value and 0xFF)
        }
    }

    object Serializer : KSerializer<RGB> {
        override val descriptor: SerialDescriptor =
            PrimitiveSerialDescriptor("dev.nercone.rcqr.core.RGB", PrimitiveKind.STRING)

        override fun serialize(encoder: Encoder, value: RGB) {
            encoder.encodeString(value.hex)
        }

        override fun deserialize(decoder: Decoder): RGB {
            val text: String = decoder.decodeString()
            return parse(text) ?: throw SerializationException("Not a color: $text")
        }
    }
}
