package dev.nercone.rcqr.ui.palette

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.ui.common.IconAction

/** Edits the name and the five colors of a palette, with a symbol that shows them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PaletteEditorScreen(
    draft: PaletteDraft,
    readability: Readability?,
    sample: String,
    snackbars: SnackbarHostState,
    onChange: ((PaletteDraft) -> PaletteDraft) -> Unit,
    onSave: () -> Unit,
    onDelete: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var isDiscarding: Boolean by rememberSaveable { mutableStateOf(false) }
    val leave: () -> Unit = { if (draft.isChanged) isDiscarding = true else onClose() }
    BackHandler(onBack = leave)
    if (isDiscarding) DiscardDialog(onDiscard = onClose, onKeep = { isDiscarding = false })

    Scaffold(
        modifier = modifier,
        snackbarHost = { SnackbarHost(snackbars) },
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(if (draft.id == null) R.string.editor_new else R.string.editor_edit)) },
                navigationIcon = { IconAction(R.drawable.ic_close, stringResource(R.string.close), onClick = leave) },
                actions = {
                    Button(
                        onClick = onSave,
                        modifier = Modifier.padding(horizontal = 8.dp),
                        enabled = readability != null && readability != Readability.NONE,
                    ) {
                        Text(stringResource(R.string.save))
                    }
                },
            )
        },
    ) { padding ->
        val form: @Composable (Modifier) -> Unit = {
            PaletteForm(
                draft = draft,
                readability = readability,
                onName = { name -> onChange { it.withName(name) } },
                onPick = { place -> onChange { it.copy(picked = place) } },
                onDelete = if (draft.id != null) onDelete else null,
                modifier = it,
            )
        }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val isHigh: Boolean = maxHeight >= maxWidth
            if (!isHigh || maxWidth >= 840.dp) {
                Row(Modifier.fillMaxSize().padding(padding)) {
                    Box(
                        modifier = Modifier.weight(1f).fillMaxHeight().padding(24.dp),
                        contentAlignment = if (isHigh) Alignment.TopCenter else Alignment.Center,
                    ) {
                        PalettePreview(draft.palette, readability, sample, Modifier.widthIn(max = 520.dp))
                    }
                    Box(Modifier.weight(1.2f).fillMaxHeight()) {
                        form(Modifier.verticalScroll(rememberScrollState()).padding(16.dp))
                        Panel(draft, onChange, Modifier.align(Alignment.BottomCenter))
                    }
                }
            } else {
                val scroll: ScrollState = rememberScrollState()
                KeepPreviewInSight(scroll, isPicking = draft.picked != null)
                Column(
                    modifier = Modifier.verticalScroll(scroll).padding(padding).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    PalettePreview(draft.palette, readability, sample, Modifier.widthIn(max = PREVIEW))
                    form(Modifier)
                }
                val room: Dp = maxHeight - padding.calculateTopPadding() - PREVIEW - 80.dp
                draft.picked?.let { place ->
                    ColorPickerSheet(
                        place = place,
                        color = draft.colors[place],
                        room = room,
                        change = colorChange(place, onChange),
                        onClose = { onChange { it.copy(picked = null) } },
                    )
                }
            }
        }
    }
}

@Composable
private fun Panel(draft: PaletteDraft, onChange: ((PaletteDraft) -> PaletteDraft) -> Unit, modifier: Modifier) {
    val picked: Int? = draft.picked
    var last: Int by remember { mutableIntStateOf(picked ?: 0) }
    if (picked != null) last = picked
    val close: () -> Unit = { onChange { it.copy(picked = null) } }
    BackHandler(enabled = picked != null, onBack = close)
    AnimatedVisibility(
        visible = picked != null,
        modifier = modifier,
        enter = slideInVertically { it } + fadeIn(),
        exit = slideOutVertically { it } + fadeOut(),
    ) {
        ColorPickerPanel(last, draft.colors[last], colorChange(last, onChange), close)
    }
}

private fun colorChange(place: Int, onChange: ((PaletteDraft) -> PaletteDraft) -> Unit): ColorChange =
    ColorChange(
        onSliders = { color -> onChange { it.withColor(place, color) } },
        onHex = { color -> onChange { it.withColor(place, color) } },
    )

/** Shows the preview above the picker, and goes back to where the form was afterwards. */
@Composable
private fun KeepPreviewInSight(scroll: ScrollState, isPicking: Boolean) {
    var before: Int by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(isPicking) {
        if (isPicking) {
            before = scroll.value
            scroll.animateScrollTo(0)
        } else if (before > 0) {
            scroll.animateScrollTo(before)
            before = 0
        }
    }
}

/** The largest width of the preview above the form. */
private val PREVIEW: Dp = 200.dp
