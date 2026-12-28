package dev.nercone.rcqr

import dev.nercone.rcqr.ui.common.VisibleText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same cases as in apps/ios/RCQRTests/TextTests.swift, and a few more. Those about links need Android. */
class TextTest {
    @Test
    fun hiddenCharactersAreWrittenOut() {
        assertEquals("a\\u{202E}b\\u{200B}c\\u{7}", VisibleText.of("a\u202Eb\u200Bc\u0007"))
        for (hidden in listOf(
            0x0, 0xD, 0x7F, 0x85, 0xAD, 0x34F, 0x61C, 0x115F, 0x180E, 0x200E, 0x2028, 0x2029, 0x2066, 0x2800, 0x3164,
            0xFEFF, 0xFFA0, 0x1D173, 0xE0041, 0xE0FFF, 0xD800,
        )) {
            val text = "\\u{${hidden.toString(16).uppercase()}}"
            assertEquals(text, VisibleText.of(String(Character.toChars(hidden))))
        }
        assertEquals("00 AB", VisibleText.hex(byteArrayOf(0, 171.toByte())))
    }

    @Test
    fun whatEmojiNamesAndScriptsNeedStays() {
        val plain = "日本語\n\tمرحبا 👨\u200D👩\u200D👧 ❤\uFE0F 葛\uDB40\uDD00 می\u200Cخواهم 🎨"
        assertEquals(plain, VisibleText.of(plain))
        assertFalse(VisibleText.isPlain(plain))
        for (text in listOf("\u200D", "\uFE0F", "葛\uDB40\uDD00", "\u202E")) assertFalse(VisibleText.isPlain(text))
        assertTrue(VisibleText.isPlain("日本語\n🎨"))
    }
}
