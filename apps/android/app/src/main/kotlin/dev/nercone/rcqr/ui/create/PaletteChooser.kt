package dev.nercone.rcqr.ui.create

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.PalettePreset
import dev.nercone.rcqr.data.SavedPalette
import dev.nercone.rcqr.ui.common.TonalButton

/** The palettes of the specification and those of the person, and ways to make more. */
@Composable
fun PaletteChooser(
    palettes: List<SavedPalette>,
    selected: Palette,
    chosen: String?,
    onSelect: (PaletteOption) -> Unit,
    onNew: () -> Unit,
    onEdit: (SavedPalette) -> Unit,
    onCustomize: (Palette, String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val options: List<PaletteOption> = options(palettes, selected)
    val current: PaletteOption = checkNotNull(PaletteOption.current(options, selected, chosen))
    val list: LazyListState = rememberLazyListState()
    LaunchedEffect(current.key, options.size) {
        val place: Int = options.indexOf(current)
        val isInSight: Boolean = list.layoutInfo.visibleItemsInfo.any {
            it.key == current.key && it.offset + it.size <= list.layoutInfo.viewportEndOffset
        }
        if (!isInSight) list.animateScrollToItem(place)
    }

    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            text = stringResource(R.string.palette),
            modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
            style = MaterialTheme.typography.titleMedium,
        )
        LazyRow(
            modifier = Modifier.selectableGroup(),
            state = list,
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(options, key = PaletteOption::key) { option ->
                PaletteTile(option.name, option.palette, option === current, onClick = { onSelect(option) })
            }
            item(key = "new") { NewPaletteTile(onNew) }
        }
        Box(Modifier.padding(horizontal = 16.dp)) {
            TonalButton(
                icon = R.drawable.ic_edit,
                label = stringResource(if (current.saved != null) R.string.palette_edit else R.string.palette_customize),
            ) {
                val saved: SavedPalette? = current.saved
                if (saved != null) onEdit(saved) else onCustomize(current.palette, current.name.takeUnless { current.key == OTHER })
            }
        }
    }
}

@Composable
private fun options(palettes: List<SavedPalette>, selected: Palette): List<PaletteOption> {
    val known: List<PaletteOption> = PalettePreset.entries.map {
        PaletteOption(it.name, stringResource(it.label), it.palette)
    } + palettes.map { PaletteOption(it.id, it.name, it.palette, it) }
    if (known.any { it.palette == selected }) return known
    // Those of a saved code whose palette was deleted or changed since.
    return known + PaletteOption(OTHER, stringResource(R.string.palette_other), selected)
}

/** The key of the colors that are from no palette, and so have no name to copy. */
private const val OTHER = "other"

@get:StringRes
private val PalettePreset.label: Int
    get() = when (this) {
        PalettePreset.DARK -> R.string.palette_dark
        PalettePreset.LIGHT -> R.string.palette_light
        PalettePreset.VIVID -> R.string.palette_vivid
    }
