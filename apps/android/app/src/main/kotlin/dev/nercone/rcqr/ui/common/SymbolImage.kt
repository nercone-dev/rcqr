package dev.nercone.rcqr.ui.common

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.SymbolColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A symbol with its margin, in which every module has the same whole number of pixels where there is room. */
@Composable
fun SymbolImage(colors: SymbolColors, background: Color, description: String?, modifier: Modifier = Modifier) {
    val image: ImageBitmap = remember(colors) {
        Bitmap.createBitmap(colors.pixels, colors.size, colors.size, Bitmap.Config.ARGB_8888).asImageBitmap()
    }
    val semantics: Modifier = if (description == null) {
        Modifier
    } else {
        Modifier.semantics {
            role = Role.Image
            contentDescription = description
        }
    }
    Canvas(modifier.aspectRatio(1f).then(semantics)) {
        drawRect(background)
        val modules: Int = colors.size + 2 * RCQR.QUIET_ZONE
        val side: Int = size.minDimension.toInt()
        val drawn: Int = if (side >= modules) side / modules * colors.size else side * colors.size / modules
        val start: Int = (side - drawn) / 2
        drawImage(
            image = image,
            dstOffset = IntOffset(start, start),
            dstSize = IntSize(drawn, drawn),
            filterQuality = if (side >= modules) FilterQuality.None else FilterQuality.Medium,
        )
    }
}

/** The symbol for a text, computed in the background; only the background color until then. */
@Composable
fun SymbolPreview(text: String, palette: Palette, level: ErrorCorrection, modifier: Modifier = Modifier) {
    val colors: SymbolColors? by produceState<SymbolColors?>(null, text, palette, level) {
        value = withContext(Dispatchers.Default) { runCatching { RCQR.colors(text, palette, level) }.getOrNull() }
    }
    val background: Color = palette.background.toColor()
    when (val known: SymbolColors? = colors) {
        null -> Canvas(modifier.aspectRatio(1f)) { drawRect(background) }
        else -> SymbolImage(known, background, null, modifier)
    }
}
