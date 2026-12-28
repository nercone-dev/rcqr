package dev.nercone.rcqr.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp

/** Buttons of equal size in two columns, or in one for large letters. Each takes the modifier it is given. */
@Composable
fun ButtonGrid(buttons: List<@Composable (Modifier) -> Unit>, modifier: Modifier = Modifier) {
    val columns: Int = if (LocalDensity.current.fontScale >= LARGE_FONT) 1 else 2
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (row in buttons.chunked(columns)) {
            Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (button in row) button(Modifier.weight(1f).fillMaxHeight())
            }
        }
    }
}

/** The font scale from which on there is no room beside each other for what usually is. */
const val LARGE_FONT: Float = 1.5f
