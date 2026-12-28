package dev.nercone.rcqr.ui.palette

import dev.nercone.rcqr.core.HSV
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.data.SavedPalette
import java.text.BreakIterator
import java.util.Locale
import kotlinx.serialization.Serializable

/** Colors that are being edited. */
@Serializable
data class PaletteDraft(
    /** That of the saved palette which is edited; `null` for a new one. */
    val id: String?,
    val name: String,
    /**
     * In the order of [Palette.colors]. Kept as [HSV], as the hue of a gray and
     * the saturation of black would be lost otherwise.
     */
    val colors: List<HSV>,
    /** The color whose picker is open. */
    val picked: Int? = null,
    private val originalName: String = name,
    private val originalColors: List<HSV> = colors,
) {
    val palette: Palette
        get() = Palette.of(colors.map(HSV::toRGB))

    val isChanged: Boolean
        // What a slider changes by less than a color can show is no change.
        get() = name != originalName || palette != Palette.of(originalColors.map(HSV::toRGB))

    fun withName(name: String): PaletteDraft = copy(name = cut(name))

    fun withColor(place: Int, color: HSV): PaletteDraft =
        copy(colors = colors.mapIndexed { i, old -> if (i == place) color else old })

    /** With a color of which the hue and saturation are only known as far as [RGB] tells them. */
    fun withColor(place: Int, color: RGB): PaletteDraft =
        if (color == colors[place].toRGB()) this else withColor(place, HSV.of(color))

    companion object {
        /** The most characters of a name, as people count them. Longer ones are of no use on a tile. */
        private const val NAME_LENGTH = 40

        /** The beginning of a name, which does not end in the middle of an emoji or of a letter with its accents. */
        private fun cut(name: String): String {
            val characters: BreakIterator = BreakIterator.getCharacterInstance(Locale.ROOT).apply { setText(name) }
            val end: Int = characters.next(NAME_LENGTH)
            return if (end == BreakIterator.DONE) name else name.substring(0, end)
        }

        fun of(saved: SavedPalette): PaletteDraft =
            PaletteDraft(saved.id, saved.name, saved.palette.colors.map(HSV::of))

        fun new(name: String, from: Palette): PaletteDraft =
            PaletteDraft(null, name, from.colors.map(HSV::of))
    }
}
