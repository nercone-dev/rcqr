package dev.nercone.rcqr.ui.common

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import dev.nercone.rcqr.core.Palette

/** The colors of a palette as a symbol shows them: the layers over each other, with the front in the lower right. */
@Composable
fun PaletteSwatch(palette: Palette, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        drawRect(palette.background.toColor())
        val unit: Float = size.minDimension / 8f
        val layer = Size(unit * 4f, unit * 4f)
        // The corners in which a symbol shows each layer alone.
        drawRect(palette.red.toColor(), Offset(unit, unit * 3f), layer, alpha = 0.5f)
        drawRect(palette.green.toColor(), Offset(unit, unit), layer, alpha = 0.5f)
        drawRect(palette.blue.toColor(), Offset(unit * 3f, unit), layer, alpha = 0.5f)
        drawRect(palette.front.toColor(), Offset(unit * 4f, unit * 4f), Size(unit * 3f, unit * 3f))
    }
}
