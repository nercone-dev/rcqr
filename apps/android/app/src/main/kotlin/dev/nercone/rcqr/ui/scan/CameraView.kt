package dev.nercone.rcqr.ui.scan

import android.content.Context
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.util.Size
import android.view.View
import androidx.camera.compose.CameraXViewfinder
import androidx.camera.core.AspectRatio
import androidx.camera.core.Camera
import androidx.camera.core.CameraInfoUnavailableException
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.InitializationException
import androidx.camera.core.Preview
import androidx.camera.core.SurfaceRequest
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.viewfinder.compose.MutableCoordinateTransformer
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Matrix
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import kotlinx.coroutines.DisposableHandle
import kotlinx.coroutines.awaitCancellation

/**
 * The live picture of the camera, with an outline around each code in it.
 *
 * The camera runs as long as this is on the screen and the application visible.
 *
 * @param onOpen gets the code whose outline is tapped.
 * @param onCamera gets the camera once it runs, and `null` when it stops.
 * @param onProblem is told if there is no camera that can be used.
 */
@Composable
fun CameraView(
    outline: Outline?,
    reader: FrameReader,
    onOpen: (Long) -> Unit,
    onCamera: (Camera?) -> Unit,
    onProblem: (CameraProblem) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context: Context = LocalContext.current
    val view: View = LocalView.current
    val owner: LifecycleOwner = LocalLifecycleOwner.current
    val currentOnCamera by rememberUpdatedState(onCamera)
    val currentOnProblem by rememberUpdatedState(onProblem)
    var request: SurfaceRequest? by remember { mutableStateOf(null) }
    val transformer = remember { MutableCoordinateTransformer() }

    LaunchedEffect(owner, reader) {
        val provider: ProcessCameraProvider? = provider(context)
        if (provider == null) {
            currentOnProblem(CameraProblem.FAILED)
            return@LaunchedEffect
        }
        val selector: CameraSelector? = selector(provider)
        if (selector == null) {
            currentOnProblem(CameraProblem.MISSING)
            return@LaunchedEffect
        }
        val executor: ExecutorService = Executors.newSingleThreadExecutor()
        val preview: Preview = Preview.Builder()
            .setResolutionSelector(resolution(PICTURE))
            .build()
            .apply { setSurfaceProvider { request = it } }
        val analysis: ImageAnalysis = ImageAnalysis.Builder()
            .setResolutionSelector(resolution(PICTURE))
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888)
            .build()
            .apply { setAnalyzer(executor, reader) }
        // Turning the device by half does not make the activity anew, as nothing else would change.
        val turning: DisposableHandle = onRotation(view) {
            preview.targetRotation = it
            analysis.targetRotation = it
        }
        try {
            val camera: Camera? = bind(provider, owner, selector, preview, analysis)
            if (camera == null) {
                currentOnProblem(CameraProblem.FAILED)
            } else {
                reader.facing = camera.cameraInfo.lensFacing
                currentOnCamera(camera)
            }
            awaitCancellation()
        } finally {
            turning.dispose()
            analysis.clearAnalyzer()
            provider.unbind(preview, analysis)
            executor.shutdown()
            currentOnCamera(null)
        }
    }

    // What the gestures below need is that of the moment.
    val currentOutline by rememberUpdatedState(outline)
    val currentOnOpen by rememberUpdatedState(onOpen)
    val tapping: Modifier = Modifier.pointerInput(transformer) {
        awaitEachGesture {
            // Before the picture, which focuses where it is tapped.
            val down: PointerInputChange = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val resolution: Size = request?.resolution ?: return@awaitEachGesture
            val places: List<List<Offset>> = currentOutline?.onScreen(resolution, transformer).orEmpty()
            // The code as it is now: when the finger is lifted, others may be in sight.
            val id: Long = currentOutline?.ids?.getOrNull(places.indexOfFirst { down.position.isInside(it) }) ?: return@awaitEachGesture
            val up: PointerInputChange = waitForUpOrCancellation(PointerEventPass.Initial) ?: return@awaitEachGesture
            if ((up.position - down.position).getDistance() > viewConfiguration.touchSlop) return@awaitEachGesture
            up.consume()
            currentOnOpen(id)
        }
    }

    Box(modifier.then(tapping)) {
        request?.let {
            CameraXViewfinder(
                surfaceRequest = it,
                modifier = Modifier.fillMaxSize(),
                coordinateTransformer = transformer,
                isTapToFocusEnabled = true,
                isPinchToZoomEnabled = true,
            )
            LiveOutline(outline, it.resolution, transformer)
        }
    }
}

@Composable
private fun LiveOutline(outline: Outline?, resolution: Size, transformer: MutableCoordinateTransformer) {
    var last: Outline? by remember { mutableStateOf(outline) }
    if (outline != null) last = outline
    val opacity: Float by animateFloatAsState(if (outline != null) 1f else 0f, label = "outline")
    val color: Color = MaterialTheme.colorScheme.primary
    val onColor: Color = MaterialTheme.colorScheme.onPrimary
    val painter = remember { NumberPainter() }
    Canvas(Modifier.fillMaxSize()) {
        val shown: Outline = last ?: return@Canvas
        shown.onScreen(resolution, transformer).forEachIndexed { place, corners ->
            drawOutline(corners, color, opacity)
            val number: Int = shown.numbers.getOrNull(place) ?: return@forEachIndexed
            if (outline != null) painter.draw(this, number, corners.reduce(Offset::plus) / 4f, color, onColor)
        }
    }
}

/** The corners of each symbol where the picture of the camera shows them. */
private fun Outline.onScreen(resolution: Size, transformer: MutableCoordinateTransformer): List<List<Offset>> {
    val corners: FloatArray = scaledTo(resolution.width, resolution.height)
    val toScreen = Matrix(transformer.transformMatrix.values.copyOf()).apply { invert() }
    return List(corners.size / 2) { toScreen.map(Offset(corners[it * 2], corners[it * 2 + 1])) }.chunked(4)
}

/** Whether a point lies between lines around these corners. */
private fun Offset.isInside(corners: List<Offset>): Boolean {
    val turns: List<Float> = corners.indices.map { i ->
        val (from: Offset, to: Offset) = corners[i] to corners[(i + 1) % corners.size]
        (to.x - from.x) * (y - from.y) - (to.y - from.y) * (x - from.x)
    }
    return turns.all { it > 0 } || turns.all { it < 0 }
}

/** Tells the rotation of the display that a view is on, now and whenever it changes. */
private fun onRotation(view: View, onChange: (Int) -> Unit): DisposableHandle {
    val displays: DisplayManager = view.context.getSystemService(DisplayManager::class.java)
    val listener = object : DisplayManager.DisplayListener {
        override fun onDisplayChanged(displayId: Int) {
            view.display?.takeIf { it.displayId == displayId }?.let { onChange(it.rotation) }
        }

        override fun onDisplayAdded(displayId: Int) = Unit

        override fun onDisplayRemoved(displayId: Int) = Unit
    }
    view.display?.let { onChange(it.rotation) }
    displays.registerDisplayListener(listener, Handler(Looper.getMainLooper()))
    return DisposableHandle { displays.unregisterDisplayListener(listener) }
}

private suspend fun provider(context: Context): ProcessCameraProvider? =
    try {
        ProcessCameraProvider.awaitInstance(context)
    } catch (_: InitializationException) {
        null
    }

private fun selector(provider: ProcessCameraProvider): CameraSelector? =
    listOf(CameraSelector.DEFAULT_BACK_CAMERA, CameraSelector.DEFAULT_FRONT_CAMERA).firstOrNull {
        try {
            provider.hasCamera(it)
        } catch (_: CameraInfoUnavailableException) {
            false
        }
    }

private fun bind(
    provider: ProcessCameraProvider,
    owner: LifecycleOwner,
    selector: CameraSelector,
    preview: Preview,
    analysis: ImageAnalysis,
): Camera? =
    try {
        provider.bindToLifecycle(owner, selector, preview, analysis)
    } catch (_: RuntimeException) {
        // The camera cannot give both pictures, or not now.
        null
    }

/** Both pictures have the same shape, so that places in one can be found in the other. */
private fun resolution(size: Size): ResolutionSelector =
    ResolutionSelector.Builder()
        .setAspectRatioStrategy(
            AspectRatioStrategy(AspectRatio.RATIO_16_9, AspectRatioStrategy.FALLBACK_RULE_AUTO),
        )
        .setResolutionStrategy(
            ResolutionStrategy(size, ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER),
        )
        .build()

/** The finer the picture, the smaller and the farther away a code can be. */
private val PICTURE: Size = Size(1920, 1080)
