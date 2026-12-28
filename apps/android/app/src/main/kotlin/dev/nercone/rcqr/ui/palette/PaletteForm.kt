package dev.nercone.rcqr.ui.palette

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItemColors
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.ui.common.ReadabilityBadge
import dev.nercone.rcqr.ui.common.toColor

/** The names of the colors of a palette, in the order of [Palette.colors]. */
val COLOR_NAMES: List<Int> = listOf(
    R.string.editor_front,
    R.string.editor_background,
    R.string.editor_red,
    R.string.editor_green,
    R.string.editor_blue,
)

/** The front and the background; the layers follow them. */
private const val SURFACE_COLORS = 2

/**
 * Everything about a palette that can be changed, as a list.
 *
 * @param onDelete is `null` for a palette that is not saved yet.
 */
@Composable
fun PaletteForm(
    draft: PaletteDraft,
    readability: Readability?,
    onName: (String) -> Unit,
    onPick: (Int) -> Unit,
    onDelete: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val colors: List<RGB> = draft.palette.colors
    Column(modifier, verticalArrangement = Arrangement.spacedBy(24.dp)) {
        if (readability != null) ReadabilityBadge(readability, Modifier.fillMaxWidth())
        OutlinedTextField(
            value = draft.name,
            onValueChange = onName,
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.editor_name)) },
            singleLine = true,
            shape = MaterialTheme.shapes.large,
        )
        Section(R.string.editor_colors) {
            for (i in 0..<SURFACE_COLORS) ColorRow(COLOR_NAMES[i], colors[i], i, SURFACE_COLORS) { onPick(i) }
        }
        Section(R.string.editor_layers, R.string.editor_layers_note) {
            for (i in SURFACE_COLORS..<colors.size) {
                ColorRow(COLOR_NAMES[i], colors[i], i - SURFACE_COLORS, colors.size - SURFACE_COLORS) { onPick(i) }
            }
        }
        if (onDelete != null) DeleteRow(onDelete)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Section(title: Int, note: Int? = null, rows: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            text = stringResource(title),
            modifier = Modifier.semantics { heading() },
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.titleSmall,
        )
        Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) { rows() }
        if (note != null) {
            Text(
                text = stringResource(note),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ColorRow(name: Int, color: RGB, place: Int, count: Int, onClick: () -> Unit) {
    SegmentedListItem(
        onClick = onClick,
        shapes = ListItemDefaults.segmentedShapes(place, count),
        trailingContent = { ColorCircle(color.toColor(), 32.dp) },
        supportingContent = { Text("#${color.hex}", style = LocalTextStyle.current.copy(textDirection = TextDirection.Ltr)) },
        colors = rowColors(),
    ) {
        Text(stringResource(name))
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DeleteRow(onDelete: () -> Unit) {
    val error: Color = MaterialTheme.colorScheme.error
    SegmentedListItem(
        onClick = onDelete,
        shapes = ListItemDefaults.segmentedShapes(0, 1),
        leadingContent = { Icon(painterResource(R.drawable.ic_delete), contentDescription = null, tint = error) },
        supportingContent = { Text(stringResource(R.string.editor_delete_note)) },
        colors = rowColors(),
    ) {
        Text(stringResource(R.string.editor_delete), color = error)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun rowColors(): ListItemColors =
    ListItemDefaults.segmentedColors(containerColor = MaterialTheme.colorScheme.surfaceContainer)

/** A color, with a line around it, as it may be that of what is behind it. */
@Composable
fun ColorCircle(color: Color, size: Dp, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.size(size),
        shape = CircleShape,
        color = color,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
        content = {},
    )
}
