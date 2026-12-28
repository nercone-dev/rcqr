package dev.nercone.rcqr.ui.create

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.ui.common.SymbolImage
import dev.nercone.rcqr.ui.common.VisibleText
import dev.nercone.rcqr.ui.common.toColor

/**
 * The symbol, or what is in its way.
 *
 * @param side how large the symbol may be. A text takes at least this height,
 *   and more if it needs it.
 */
@Composable
fun SymbolCard(symbol: SymbolState, palette: Palette, side: Dp, modifier: Modifier = Modifier) {
    val shape = MaterialTheme.shapes.extraLarge
    if (symbol is SymbolState.Ready) {
        val description: String = stringResource(R.string.code_of, VisibleText.of(symbol.content.text))
        val background: Color = symbol.content.palette.background.toColor()
        Surface(modifier.size(side), shape, palette.background.toColor()) {
            SymbolImage(symbol.colors, background, description)
        }
        return
    }
    val scheme = MaterialTheme.colorScheme
    val isProblem: Boolean = symbol != SymbolState.Empty
    Surface(modifier, shape, if (isProblem) scheme.errorContainer else scheme.surfaceContainerHigh) {
        Column(
            modifier = Modifier.widthIn(max = maxOf(side, TEXT_WIDTH)).fillMaxWidth().heightIn(min = side).padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(
                painter = painterResource(if (isProblem) R.drawable.ic_warning else R.drawable.ic_qr_code_2),
                contentDescription = null,
                modifier = Modifier.size(48.dp),
            )
            Text(
                text = when (symbol) {
                    is SymbolState.TooLong -> tooLong(symbol.level)
                    is SymbolState.Failed -> stringResource(R.string.failed)
                    else -> stringResource(R.string.text_empty)
                },
                modifier = if (isProblem) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier,
                style = MaterialTheme.typography.bodyLarge,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/** A text gets this width also where the keyboard leaves a symbol less. */
private val TEXT_WIDTH: Dp = 300.dp

@Composable
private fun tooLong(level: ErrorCorrection): String =
    if (level == ErrorCorrection.L) {
        stringResource(R.string.text_too_long_for_any)
    } else {
        stringResource(R.string.text_too_long, level.name)
    }
