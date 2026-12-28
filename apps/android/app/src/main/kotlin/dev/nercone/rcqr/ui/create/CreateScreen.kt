package dev.nercone.rcqr.ui.create

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.data.SavedPalette
import dev.nercone.rcqr.ui.common.ReadabilityBadge

/** Makes codes: the text, the preview below or beside it, and everything else that changes it. */
@Composable
fun CreateScreen(
    model: CreateViewModel,
    onNewPalette: () -> Unit,
    onEditPalette: (SavedPalette) -> Unit,
    onCustomizePalette: (Palette, String?) -> Unit,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
) {
    val symbol: SymbolState by model.symbol.collectAsStateWithLifecycle()
    val palette: Palette by model.palette.collectAsStateWithLifecycle()
    val readability: Readability by model.readability.collectAsStateWithLifecycle()
    val chosen: String? by model.chosenPalette.collectAsStateWithLifecycle()
    val level: ErrorCorrection by model.level.collectAsStateWithLifecycle()
    val palettes: List<SavedPalette> by model.palettes.collectAsStateWithLifecycle()

    val ready: SymbolState.Ready? = symbol as? SymbolState.Ready
    val choices: @Composable () -> Unit = {
        CreateActions(ready, model)
        PaletteChooser(
            palettes = palettes,
            selected = palette,
            chosen = chosen,
            onSelect = { model.choose(it.palette, it.key) },
            onNew = onNewPalette,
            onEdit = onEditPalette,
            onCustomize = onCustomizePalette,
        )
        if (readability != Readability.ALL) {
            ReadabilityBadge(readability, Modifier.fillMaxWidth().padding(horizontal = 16.dp))
        }
        LevelChooser(level, onSelect = model::choose)
    }

    BoxWithConstraints(modifier.fillMaxSize()) {
        val isHigh: Boolean = maxHeight >= maxWidth
        if (!isHigh || maxWidth >= 840.dp) {
            Row(Modifier.fillMaxSize().padding(contentPadding)) {
                BoxWithConstraints(
                    modifier = Modifier.weight(1f).fillMaxHeight().padding(24.dp),
                    // Beside the text, which is not in the middle of a high window.
                    contentAlignment = if (isHigh) Alignment.TopCenter else Alignment.Center,
                ) {
                    val side: Dp = minOf(maxWidth, maxHeight, 520.dp)
                    // Only a text can be higher than the window.
                    Box(if (ready == null) Modifier.verticalScroll(rememberScrollState()) else Modifier) {
                        SymbolCard(symbol, palette, side)
                    }
                }
                Column(
                    modifier = Modifier.weight(1.2f).verticalScroll(rememberScrollState()).padding(vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(24.dp),
                ) {
                    TextInput(model.text)
                    choices()
                }
            }
        } else {
            var fieldHeight: Dp by remember { mutableStateOf(0.dp) }
            val density: Density = LocalDensity.current
            // Smaller where the keyboard leaves less room, so that it stays in sight below the text.
            val room: Dp =
                maxHeight - contentPadding.calculateTopPadding() - contentPadding.calculateBottomPadding() - fieldHeight - 40.dp
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(contentPadding)
                    .padding(top = 8.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                TextInput(model.text, Modifier.onSizeChanged { fieldHeight = with(density) { it.height.toDp() } })
                SymbolCard(symbol, palette, room.coerceIn(120.dp, 300.dp))
                Column(verticalArrangement = Arrangement.spacedBy(24.dp)) { choices() }
            }
        }
    }
}
