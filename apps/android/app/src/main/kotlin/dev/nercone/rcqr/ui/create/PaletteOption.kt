package dev.nercone.rcqr.ui.create

import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.data.SavedPalette

/**
 * A palette that can be chosen.
 *
 * @property key tells it from others, which can have the same colors: the name of a preset, or the ID of a saved one.
 */
data class PaletteOption(val key: String, val name: String, val palette: Palette, val saved: SavedPalette? = null) {
    companion object {
        /**
         * The option that shows the colors in use: the one that was chosen, unless its
         * colors are others by now, and else the first one that has them.
         */
        fun current(options: List<PaletteOption>, palette: Palette, chosen: String?): PaletteOption? {
            val matching: List<PaletteOption> = options.filter { it.palette == palette }
            return matching.firstOrNull { it.key == chosen } ?: matching.firstOrNull()
        }
    }
}
