package dev.nercone.rcqr.ui.palette

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetState
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.HSV
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.ui.common.IconAction
import dev.nercone.rcqr.ui.common.toColor

/** What changes a color of a draft. */
class ColorChange(val onSliders: (HSV) -> Unit, val onHex: (RGB) -> Unit)

/**
 * Picks a color in a sheet, which leaves what is above it as bright as it
 * was, as the preview there changes along.
 *
 * @param room the height that the sheet may take.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ColorPickerSheet(place: Int, color: HSV, room: Dp, change: ColorChange, onClose: () -> Unit) {
    val state: SheetState =
        rememberBottomSheetState(SheetValue.Hidden, enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded))
    ModalBottomSheet(onDismissRequest = onClose, sheetState = state, scrimColor = Color.Transparent) {
        // The keyboard lifts the sheet, so that much less of it fits below the preview.
        val keyboard: Dp = WindowInsets.ime.asPaddingValues().calculateBottomPadding()
        val height: Dp = (room - keyboard).coerceAtLeast(LEAST_HEIGHT)
        ColorPicker(place, color, change, Modifier.heightIn(max = height).padding(bottom = 8.dp))
    }
}

/** The same at the bottom of the form, where the preview is beside it. */
@Composable
fun ColorPickerPanel(place: Int, color: HSV, change: ColorChange, onClose: () -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shadowElevation = 3.dp,
    ) {
        ColorPicker(place, color, change, Modifier.padding(vertical = 16.dp), onClose)
    }
}

@Composable
private fun ColorPicker(
    place: Int,
    color: HSV,
    change: ColorChange,
    modifier: Modifier = Modifier,
    onClose: (() -> Unit)? = null,
) {
    Column(
        modifier = modifier.verticalScroll(rememberScrollState()).padding(horizontal = 24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ColorCircle(color.toRGB().toColor(), 40.dp)
            Text(
                text = stringResource(COLOR_NAMES[place]),
                modifier = Modifier.weight(1f).semantics { heading() },
                style = MaterialTheme.typography.titleLarge,
            )
            if (onClose != null) IconAction(R.drawable.ic_close, stringResource(R.string.close), onClick = onClose)
        }
        key(place) {
            ColorSliders(color, change.onSliders)
            HexField(color.toRGB(), change.onHex)
        }
    }
}

/** Enough for a slider or the field, and the name of the color. The rest can be scrolled to. */
private val LEAST_HEIGHT: Dp = 180.dp
