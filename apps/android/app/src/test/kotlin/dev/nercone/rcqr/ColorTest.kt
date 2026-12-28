package dev.nercone.rcqr

import dev.nercone.rcqr.core.HSV
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.ui.create.PaletteOption
import dev.nercone.rcqr.ui.palette.PaletteDraft
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ColorTest {
    @Test
    fun hexadecimalDigits() {
        assertEquals(RGB(0x4C, 0x71, 0xAE), RGB.parse("4c71AE"))
        assertEquals(RGB(0, 0, 10), RGB.parse(" #00000a "))
        assertEquals("00000A", RGB(0, 0, 10).hex)
        assertEquals(0xFFD23337.toInt(), RGB(210, 51, 55).argb)
        for (text in listOf("", "#", "12345", "1234567", "12345G", "##12345", "-12345", "１２３４５６")) {
            assertNull(text, RGB.parse(text))
        }
    }

    @Test
    fun knownHues() {
        val expected: Map<RGB, HSV> = mapOf(
            RGB(255, 0, 0) to HSV(0f, 1f, 1f),
            RGB(255, 255, 0) to HSV(60f, 1f, 1f),
            RGB(0, 255, 0) to HSV(120f, 1f, 1f),
            RGB(0, 255, 255) to HSV(180f, 1f, 1f),
            RGB(0, 0, 255) to HSV(240f, 1f, 1f),
            RGB(255, 0, 255) to HSV(300f, 1f, 1f),
            RGB(0, 0, 0) to HSV(0f, 0f, 0f),
            RGB(255, 255, 255) to HSV(0f, 0f, 1f),
        )
        for ((color, hsv) in expected) {
            assertEquals(hsv, HSV.of(color))
            assertEquals(color, hsv.toRGB())
        }
        assertEquals(RGB(255, 0, 0), HSV(360f, 1f, 1f).toRGB())
    }

    @Test
    fun everyColorSurvivesTheEditor() {
        for (value in 0..0xFFFFFF step 7) {
            val color = RGB(value shr 16, value shr 8 and 0xFF, value and 0xFF)
            assertEquals(color, HSV.of(color).toRGB())
        }
    }

    @Test
    fun palettesAsBytes() {
        val palette = Palette(RGB(255, 254, 253), RGB(24, 24, 24), RGB(210, 51, 55), RGB(75, 143, 92), RGB(76, 113, 174))
        assertEquals(15, palette.toBytes().size)
        assertEquals(palette, Palette.of(palette.toBytes()))
    }

    @Test
    fun draftsKeepWhatWasNotChanged() {
        val white = RGB(255, 255, 255)
        val draft: PaletteDraft = PaletteDraft.new("a", Palette(white, white, white, white, white))
        assertFalse(draft.isChanged)
        assertFalse(draft.copy(picked = 3).isChanged)
        assertFalse(draft.withColor(2, white).isChanged)
        assertTrue(draft.copy(name = "b").isChanged)
        val blue: PaletteDraft = draft.withColor(4, RGB(0, 0, 255))
        assertTrue(blue.isChanged)
        assertFalse(blue.withColor(4, white).isChanged)
        assertEquals(Palette(white, white, white, white, RGB(0, 0, 255)), blue.palette)
        // The hue of a color without saturation stays where its slider is.
        val gray: PaletteDraft = blue.withColor(4, blue.colors[4].copy(saturation = 0f))
        assertEquals(240f, gray.withColor(4, gray.palette.blue).colors[4].hue, 0f)
    }

    @Test
    fun palettesWithTheSameColorsCanBeToldApart() {
        val (white: RGB, black: RGB) = RGB(255, 255, 255) to RGB(0, 0, 0)
        val (light: Palette, dark: Palette) = List(2) { Palette.of(List(5) { _ -> if (it == 0) white else black }) }
        val preset = PaletteOption("LIGHT", "Light", light)
        val copy = PaletteOption("a", "Copy", light)
        val again = PaletteOption("b", "Copy", light)
        val options: List<PaletteOption> = listOf(preset, copy, again, PaletteOption("c", "Dark", dark))
        assertEquals(preset, PaletteOption.current(options, light, null))
        assertEquals(copy, PaletteOption.current(options, light, "a"))
        assertEquals(again, PaletteOption.current(options, light, "b"))
        // The one that was chosen was deleted, or has other colors now.
        assertEquals(preset, PaletteOption.current(options, light, "gone"))
        assertEquals(preset, PaletteOption.current(options, light, "c"))
        assertNull(PaletteOption.current(options, Palette(white, black, white, black, white), "a"))
    }

    @Test
    fun whatCannotBeSeenIsNoChange() {
        val gray = RGB(100, 100, 100)
        val draft: PaletteDraft = PaletteDraft.new("a", Palette(gray, gray, gray, gray, gray))
        // A gray has no hue that could be seen.
        assertFalse(draft.withColor(0, draft.colors[0].copy(hue = 200f)).isChanged)
        assertTrue(draft.withColor(0, draft.colors[0].copy(saturation = 0.5f)).isChanged)
        assertFalse(draft.withName("b").withName("a").isChanged)
    }

    @Test
    fun namesEndWithWholeCharacters() {
        val white = RGB(255, 255, 255)
        val draft: PaletteDraft = PaletteDraft.new("", Palette(white, white, white, white, white))
        assertEquals("a".repeat(40), draft.withName("a".repeat(41)).name)
        for (character in listOf("👨\u200D👩\u200D👧", "e\u0301", "🇯🇵", "葛\uDB40\uDD00", "が")) {
            assertEquals(character.repeat(40), draft.withName(character.repeat(41)).name)
            assertEquals(character.repeat(3), draft.withName(character.repeat(3)).name)
        }
        assertEquals("", draft.withName("").name)
    }
}
