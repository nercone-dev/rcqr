package dev.nercone.rcqr.ui.common

import java.util.Locale

/** Texts of codes as they can be shown without misleading anybody. */
object VisibleText {
    /**
     * What nobody sees, though it belongs to emoji, names and some scripts: the
     * joiners and the variation selectors.
     */
    private val SELECTORS_AND_JOINERS: List<IntRange> = listOf(0x200C..0x200D, 0xFE00..0xFE0F, 0xE0100..0xE01EF)

    /**
     * The characters with the property Default_Ignorable_Code_Point, which Unicode
     * promises to keep, separators of lines and paragraphs, annotations, an empty pattern of
     * Braille, and halves of characters. All marks of direction are among the first.
     */
    private val HIDDEN: List<IntRange> = listOf(
        0x00AD..0x00AD, 0x034F..0x034F, 0x061C..0x061C, 0x115F..0x1160, 0x17B4..0x17B5, 0x180B..0x180F,
        0x200B..0x200F, 0x2028..0x202E, 0x2060..0x206F, 0x2800..0x2800, 0x3164..0x3164, 0xD800..0xDFFF,
        0xFE00..0xFE0F, 0xFEFF..0xFEFF, 0xFFA0..0xFFA0, 0xFFF0..0xFFFB, 0x1BCA0..0x1BCA3, 0x1D173..0x1D17A,
        0xE0000..0xE0FFF,
    )

    /** The text with characters that hide or reorder others written out, as `\u{202E}`. */
    fun of(text: String): String = buildString {
        for (character in text.codePoints()) {
            if (isMisleading(character)) {
                append("\\u{").append(character.toString(16).uppercase(Locale.ROOT)).append('}')
            } else {
                appendCodePoint(character)
            }
        }
    }

    /** Whether a text is exactly what is seen of it, joiners and variation selectors included. */
    fun isPlain(text: String): Boolean =
        text.codePoints().noneMatch { isMisleading(it) || it in SELECTORS_AND_JOINERS }

    /** Bytes in hexadecimal digits. */
    fun hex(data: ByteArray): String = data.joinToString(" ") { "%02X".format(Locale.ROOT, it) }

    private fun isMisleading(character: Int): Boolean = when {
        character == '\n'.code || character == '\t'.code -> false
        character in SELECTORS_AND_JOINERS -> false
        else -> Character.isISOControl(character) || character in HIDDEN
    }

    private operator fun List<IntRange>.contains(character: Int): Boolean = any { character in it }
}
