package dev.nercone.rcqr.ui.palette

import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.ui.common.PaletteSwatch
import dev.nercone.rcqr.ui.common.SymbolPreview

/** A code in the colors of a palette, or the colors alone if they allow no code. */
@Composable
fun PalettePreview(palette: Palette, readability: Readability?, sample: String, modifier: Modifier = Modifier) {
    Surface(modifier, shape = MaterialTheme.shapes.extraLarge) {
        if (readability == Readability.NONE) {
            PaletteSwatch(palette, Modifier.aspectRatio(1f))
        } else {
            SymbolPreview(sample, palette, ErrorCorrection.M)
        }
    }
}
