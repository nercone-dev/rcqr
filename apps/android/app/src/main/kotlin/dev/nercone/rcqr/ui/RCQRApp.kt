package dev.nercone.rcqr.ui

import android.content.Context
import android.content.res.Resources
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.material3.TopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.core.SymbolContent
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.ui.common.IconAction
import dev.nercone.rcqr.ui.common.Messages
import dev.nercone.rcqr.ui.common.ProblemDialog
import dev.nercone.rcqr.ui.common.LicensesScreen
import dev.nercone.rcqr.ui.create.CreateScreen
import dev.nercone.rcqr.ui.create.CreateViewModel
import dev.nercone.rcqr.ui.palette.PaletteDraft
import dev.nercone.rcqr.ui.palette.PaletteEditorScreen
import dev.nercone.rcqr.ui.palette.PaletteEditorViewModel
import dev.nercone.rcqr.ui.saved.DamageDialog
import dev.nercone.rcqr.ui.saved.SavedScreen
import dev.nercone.rcqr.ui.saved.SavedViewModel
import dev.nercone.rcqr.ui.scan.ScanScreen
import dev.nercone.rcqr.ui.scan.ScanViewModel
import java.io.File
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/** The whole application: its three parts, or what is in front of them. */
@Composable
fun RCQRApp(messages: Messages) {
    val create: CreateViewModel = viewModel()
    val editor: PaletteEditorViewModel = viewModel()
    val draft: PaletteDraft? by editor.draft.collectAsStateWithLifecycle()
    val snackbars = remember { SnackbarHostState() }
    val holder = rememberSaveableStateHolder()
    ShowMessages(messages, snackbars)
    Damage(viewModel())

    var isShowingLicenses: Boolean by rememberSaveable { mutableStateOf(false) }
    val front: Front = when {
        draft != null -> Front.EDITOR
        isShowingLicenses -> Front.LICENSES
        else -> Front.MAIN
    }
    // What was in front starts anew the next time.
    LaunchedEffect(front) {
        for (other in Front.entries) if (other != front && other != Front.MAIN) holder.removeState(other.name)
    }
    Surface {
        // What is left behind keeps its state, such as how far it was scrolled. Names as keys outlive the process.
        AnimatedContent(front, label = "front") { shown ->
            holder.SaveableStateProvider(shown.name) {
                when (shown) {
                    Front.EDITOR -> Editor(editor, create, snackbars)
                    Front.LICENSES -> LicensesScreen(onClose = { isShowingLicenses = false })
                    Front.MAIN -> Main(create, editor, snackbars, onLicenses = { isShowingLicenses = true })
                }
            }
        }
    }
}

/** What fills the screen. */
private enum class Front { MAIN, EDITOR, LICENSES }

@Composable
private fun Editor(editor: PaletteEditorViewModel, create: CreateViewModel, snackbars: SnackbarHostState) {
    val current: PaletteDraft? by editor.draft.collectAsStateWithLifecycle()
    var last: PaletteDraft? by remember { mutableStateOf(current) }
    // Shown until the editor has left the screen.
    current?.let { last = it }
    val readability: Readability? by editor.readability.collectAsStateWithLifecycle()
    val shown: PaletteDraft = last ?: return
    PaletteEditorScreen(
        draft = shown,
        readability = readability,
        sample = create.text.text.toString().take(SAMPLE_LENGTH).ifEmpty { "RCQR" },
        snackbars = snackbars,
        onChange = editor::change,
        onSave = { editor.save { create.choose(it.palette, it.id) } },
        onDelete = editor::delete,
        onClose = editor::close,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Main(
    create: CreateViewModel,
    editor: PaletteEditorViewModel,
    snackbars: SnackbarHostState,
    onLicenses: () -> Unit,
) {
    val resources: Resources = LocalResources.current
    val saved: SavedViewModel = viewModel()
    val library: LibraryState by saved.state.collectAsStateWithLifecycle()
    val scan: ScanViewModel = viewModel()
    var destination: Destination by rememberSaveable { mutableStateOf(Destination.CREATE) }
    val holder = rememberSaveableStateHolder()
    val copyOf: (Palette, String) -> Unit = { palette, name ->
        editor.open(PaletteDraft.new(name, palette))
    }

    val go: (Destination) -> Unit = {
        if (destination == Destination.SCAN && it != Destination.SCAN) scan.leave()
        destination = it
    }

    // Back leads to where the application begins, and leaves it from there.
    BackHandler(enabled = destination != Destination.CREATE) { go(Destination.CREATE) }

    NavigationFrame(destination, onSelect = go) {
        // It comes back where there may be nothing to scroll that would bring it back.
        val isEmpty: Boolean = (library as? LibraryState.Loaded)?.contents?.codes?.isEmpty() == true
        val barState: TopAppBarState = remember(destination, LocalWindowInfo.current.containerSize, isEmpty) {
            TopAppBarState(-Float.MAX_VALUE, 0f, 0f)
        }
        val bar: TopAppBarScrollBehavior = TopAppBarDefaults.enterAlwaysScrollBehavior(barState)
        var controls: Dp by remember { mutableStateOf(0.dp) }
        Scaffold(
            modifier = Modifier.nestedScroll(bar.nestedScrollConnection),
            topBar = { DestinationBar(destination, bar, onLicenses) },
            snackbarHost = { SnackbarHost(snackbars, Modifier.padding(bottom = controls)) },
            contentWindowInsets = WindowInsets.safeDrawing,
        ) { padding ->
            holder.SaveableStateProvider(destination.name) {
                when (destination) {
                    Destination.CREATE -> CreateScreen(
                        model = create,
                        onNewPalette = {
                            copyOf(create.palette.value, resources.getString(R.string.editor_name_default))
                        },
                        onEditPalette = { editor.open(PaletteDraft.of(it)) },
                        onCustomizePalette = { palette, name ->
                            val copy: String? = name?.let { resources.getString(R.string.editor_copy_of, it) }
                            copyOf(palette, copy ?: resources.getString(R.string.editor_name_default))
                        },
                        contentPadding = padding,
                    )
                    Destination.SCAN -> ScanScreen(
                        model = scan,
                        isSaved = { text, level ->
                            create.isSaved(SymbolContent(text, create.palette.value, level), library)
                        },
                        onSave = { text, level -> create.save(SymbolContent(text, create.palette.value, level)) },
                        onUse = { text ->
                            create.use(text)
                            go(Destination.CREATE)
                        },
                        onControls = { controls = it },
                        contentPadding = padding,
                    )
                    Destination.SAVED -> SavedScreen(
                        model = saved,
                        onOpen = {
                            create.show(SymbolContent(it.text, it.palette, it.errorCorrection))
                            go(Destination.CREATE)
                        },
                        contentPadding = padding,
                    )
                }
            }
        }
    }
}

/** The name of the part that is shown. The picture of the camera takes the whole height instead. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DestinationBar(destination: Destination, behavior: TopAppBarScrollBehavior, onLicenses: () -> Unit) {
    if (destination == Destination.SCAN) return
    TopAppBar(
        title = { Text(stringResource(destination.label)) },
        actions = {
            if (destination == Destination.SAVED) {
                IconAction(R.drawable.ic_info, stringResource(R.string.licenses), onClick = onLicenses)
            }
        },
        scrollBehavior = behavior,
    )
}

/** Tells about a damaged library wherever the person is. */
@Composable
private fun Damage(saved: SavedViewModel) {
    val state: LibraryState by saved.state.collectAsStateWithLifecycle()
    val damaged: File = (state as? LibraryState.Loaded)?.damaged ?: return
    val context: Context = LocalContext.current
    val scope = rememberCoroutineScope()
    DamageDialog(
        onExport = { scope.launch { saved.sharing(damaged)?.let(context::startActivity) } },
        onClose = saved::forgetDamage,
    )
}

@Composable
private fun ShowMessages(messages: Messages, snackbars: SnackbarHostState) {
    val resources: Resources = LocalResources.current
    // Not the resource, whose number is another one after an update.
    var problem: String? by rememberSaveable { mutableStateOf(null) }
    problem?.let { ProblemDialog(it, onClose = { problem = null }) }
    LaunchedEffect(messages, resources) {
        // The newest one takes the place of the one before, as that may be long out of date otherwise.
        messages.flow.collectLatest { message ->
            if (message.isProblem) {
                problem = resources.getString(message.text, *message.arguments)
                return@collectLatest
            }
            val result: SnackbarResult = snackbars.showSnackbar(
                message = resources.getString(message.text, *message.arguments),
                actionLabel = message.onUndo?.let { resources.getString(R.string.undo) },
                duration = if (message.onUndo != null) SnackbarDuration.Long else SnackbarDuration.Short,
            )
            if (result == SnackbarResult.ActionPerformed) message.onUndo?.invoke()
        }
    }
}

/** A long text gives a preview whose colors are hard to see. */
private const val SAMPLE_LENGTH = 60
