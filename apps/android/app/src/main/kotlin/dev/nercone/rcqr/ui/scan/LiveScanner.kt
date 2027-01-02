package dev.nercone.rcqr.ui.scan

import android.view.Window
import androidx.activity.compose.LocalActivity
import androidx.camera.core.Camera
import androidx.camera.core.CameraState
import androidx.camera.core.TorchState
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.lifecycle.LiveData
import androidx.lifecycle.Observer
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.nercone.rcqr.R
import dev.nercone.rcqr.ui.common.Explanation
import dev.nercone.rcqr.ui.common.IconAction
import kotlinx.coroutines.delay

/** The picture of the camera with its controls on top, or why there is none. */
@Composable
fun LiveScanner(
    model: ScanViewModel,
    pickers: ImagePickers,
    onControls: (Dp) -> Unit,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
) {
    val outline: Outline? by model.outline.collectAsStateWithLifecycle()
    val codes: List<LiveCode> by model.codes.collectAsStateWithLifecycle()
    val result: ScanResult? by model.result.collectAsStateWithLifecycle()
    val isPicking: Boolean by model.isPicking.collectAsStateWithLifecycle()
    val isReadingPhoto: Boolean by model.isReadingPhoto.collectAsStateWithLifecycle()
    var camera: Camera? by remember { mutableStateOf(null) }
    var problem: CameraProblem? by remember { mutableStateOf(null) }
    val density: Density = LocalDensity.current
    var attempt: Int by remember { mutableIntStateOf(0) }

    // It is only on while its picture is of use.
    val isRunning: Boolean = result == null && !isPicking && !isReadingPhoto
    Box(modifier.fillMaxSize().background(Color.Black)) {
        if (isRunning) {
            key(attempt) {
                val reader: FrameReader = remember { model.startReading() }
                DisposableEffect(reader) { onDispose { model.stopReading(reader) } }
                CameraView(
                    outline = outline,
                    reader = reader,
                    onOpen = model::open,
                    onCamera = { camera = it },
                    onProblem = { problem = it },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        camera?.let { running ->
            Observe(running.cameraInfo.cameraState) { state: CameraState -> problem = CameraProblem.of(state) }
            LaunchedEffect(running) {
                if (model.isTorchWanted && running.cameraInfo.hasFlashUnit()) running.cameraControl.enableTorch(true)
            }
        }

        val shown: CameraProblem? = problem.takeIf { isRunning }
        if (shown == null) LightStatusBarIcons()
        if (shown != null) {
            ProblemCard(
                problem = shown,
                pickers = pickers,
                onRetry = {
                    problem = null
                    attempt++
                },
                modifier = Modifier.fillMaxSize().padding(contentPadding),
            )
        } else if (isRunning) {
            if (camera == null) Starting(Modifier.align(Alignment.Center))
            // Notes stay above the controls while there are any.
            val currentOnControls by rememberUpdatedState(onControls)
            DisposableEffect(Unit) { onDispose { currentOnControls(0.dp) } }
            Controls(
                camera = camera,
                codes = codes,
                model = model,
                pickers = pickers,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(contentPadding)
                    .onSizeChanged { onControls(with(density) { it.height.toDp() }) }
                    .padding(16.dp),
            )
        }
    }
}

@Composable
private fun ProblemCard(
    problem: CameraProblem,
    pickers: ImagePickers,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(Modifier.fillMaxSize()) {
        Explanation(
            icon = R.drawable.ic_photo_camera,
            title = stringResource(R.string.scan_problem),
            text = stringResource(problem.text),
            modifier = modifier,
        ) {
            if (problem.canRetry) Button(onRetry) { Text(stringResource(R.string.retry)) }
            PickerButtons(pickers)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Controls(
    camera: Camera?,
    codes: List<LiveCode>,
    model: ScanViewModel,
    pickers: ImagePickers,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (codes.isNotEmpty()) LiveCodes(codes, onOpen = model::open, Modifier.weight(1f, fill = false))
        AnimatedVisibility(visible = codes.isEmpty() && camera != null) { Hint() }
        HorizontalFloatingToolbar(expanded = true) {
            IconAction(R.drawable.ic_photo_library, stringResource(R.string.scan_choose_photo), onClick = pickers.onPhoto)
            IconAction(R.drawable.ic_folder_open, stringResource(R.string.scan_choose_file), onClick = pickers.onFile)
            camera?.takeIf { it.cameraInfo.hasFlashUnit() }?.let { running ->
                TorchButton(running, onChange = { model.isTorchWanted = it })
            }
        }
    }
}

/**
 * What the codes in sight say. Nothing opens by itself, so that all of them can
 * be seen before one is chosen.
 *
 * The first one is at the bottom, where it stays when others come: nothing moves
 * under the finger of somebody who is about to choose.
 */
@Composable
private fun LiveCodes(codes: List<LiveCode>, onOpen: (Long) -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.widthIn(max = 560.dp).fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
        shape = MaterialTheme.shapes.extraLarge,
        shadowElevation = 6.dp,
    ) {
        Column(Modifier.heightIn(max = 260.dp).verticalScroll(rememberScrollState(), reverseScrolling = true)) {
            codes.withIndex().reversed().forEach { (place, code) ->
                key(code.id) {
                    CodeItem(number = if (codes.size > 1) place + 1 else null, code.reading) { onOpen(code.id) }
                }
            }
        }
    }
}

/** Mostly the camera starts too soon for this to be seen, but on some devices it takes seconds. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Starting(modifier: Modifier = Modifier) {
    var isLate: Boolean by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(PATIENCE)
        isLate = true
    }
    if (isLate) {
        val description: String = stringResource(R.string.scan_starting)
        ContainedLoadingIndicator(modifier.semantics { contentDescription = description })
    }
}

/** What is behind them is dark more often than not, whatever the theme is. */
@Composable
private fun LightStatusBarIcons() {
    val window: Window = LocalActivity.current?.window ?: return
    // Beside the navigation of wide windows, the picture is only behind a part of the icons.
    if (LocalWindowInfo.current.containerDpSize.width >= 600.dp) return
    DisposableEffect(window) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        val wasDark: Boolean = controller.isAppearanceLightStatusBars
        controller.isAppearanceLightStatusBars = false
        onDispose { controller.isAppearanceLightStatusBars = wasDark }
    }
}

@Composable
private fun Hint() {
    Surface(color = Color.Black.copy(alpha = 0.6f), contentColor = Color.White, shape = CircleShape) {
        Text(
            text = stringResource(R.string.scan_hint),
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

/** Shows whether the light is really on, which the system can change, too. */
@Composable
private fun TorchButton(camera: Camera, onChange: (Boolean) -> Unit) {
    var isOn: Boolean by remember(camera) { mutableStateOf(false) }
    Observe(camera.cameraInfo.torchState) { isOn = it == TorchState.ON }
    IconAction(
        icon = if (isOn) R.drawable.ic_flashlight_on_filled else R.drawable.ic_flashlight_on,
        label = stringResource(if (isOn) R.string.scan_torch_off else R.string.scan_torch_on),
    ) {
        onChange(!isOn)
        camera.cameraControl.enableTorch(!isOn)
    }
}

@Composable
private fun <T> Observe(data: LiveData<T>, onValue: (T) -> Unit) {
    DisposableEffect(data) {
        val observer = Observer<T> { onValue(it) }
        data.observeForever(observer)
        onDispose { data.removeObserver(observer) }
    }
}

/** Milliseconds after which the person wonders. */
private const val PATIENCE = 700L
