package dev.nercone.rcqr.ui.scan

import android.content.ActivityNotFoundException
import android.net.Uri
import android.os.Build
import android.os.ext.SdkExtensions
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.ui.common.Explanation

/** Ways to choose an image. */
class ImagePickers(val onPhoto: () -> Unit, val onFile: () -> Unit)

/** Reads codes with the camera and in images. */
@Composable
fun ScanScreen(
    model: ScanViewModel,
    isSaved: (String, ErrorCorrection) -> Boolean,
    onSave: suspend (String, ErrorCorrection) -> Int?,
    onUse: (String) -> Unit,
    onControls: (Dp) -> Unit,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
) {
    val permission: CameraPermission = rememberCameraPermission()
    val result: ScanResult? by model.result.collectAsStateWithLifecycle()
    val isReadingPhoto: Boolean by model.isReadingPhoto.collectAsStateWithLifecycle()
    val pickers: ImagePickers = rememberImagePickers(model)

    val haptics = LocalHapticFeedback.current
    LaunchedEffect(result) {
        val news: ScanResult = result?.takeUnless { it.isAnnounced } ?: return@LaunchedEffect
        news.isAnnounced = true
        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
    }
    LaunchedEffect(model) { model.news.collect { haptics.performHapticFeedback(HapticFeedbackType.Confirm) } }

    Box(modifier.fillMaxSize()) {
        if (permission.isGranted) {
            LiveScanner(model, pickers, onControls, contentPadding)
        } else {
            Explanation(
                icon = R.drawable.ic_photo_camera,
                title = stringResource(R.string.scan_explanation_title),
                text = stringResource(if (permission.isBlocked) R.string.scan_denied else R.string.scan_explanation),
                modifier = Modifier.fillMaxSize().padding(contentPadding),
            ) {
                Button(
                    onClick = if (permission.isBlocked) permission.openSettings else permission.ask,
                    enabled = !isReadingPhoto,
                ) {
                    Text(stringResource(if (permission.isBlocked) R.string.scan_settings else R.string.scan_allow))
                }
                PickerButtons(pickers, isEnabled = !isReadingPhoto)
            }
        }
        result?.let { StillView(it.still, it.selected, Modifier.background(Color.Black)) }
        if (isReadingPhoto) {
            ReadingCard(onCancel = model::cancelPhoto, Modifier.align(Alignment.Center))
        }
    }

    result?.let {
        ResultSheet(
            batch = it,
            isSaved = isSaved,
            onSave = onSave,
            onUse = { text ->
                model.closeResult()
                onUse(text)
            },
            onClose = model::closeResult,
        )
    }
}

/** Tells that an image is being read, on whatever is behind it. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ReadingCard(onCancel: () -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.padding(32.dp),
        shape = MaterialTheme.shapes.extraLarge,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        shadowElevation = 6.dp,
    ) {
        Column(
            modifier = Modifier.padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            ContainedLoadingIndicator()
            Text(
                text = stringResource(R.string.scan_reading),
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                textAlign = TextAlign.Center,
            )
            FilledTonalButton(onCancel) { Text(stringResource(R.string.cancel)) }
        }
    }
}

/** Buttons with texts for choosing an image, where there is room for them. */
@Composable
fun PickerButtons(pickers: ImagePickers, isEnabled: Boolean = true) {
    FilledTonalButton(onClick = pickers.onPhoto, enabled = isEnabled) {
        Icon(painterResource(R.drawable.ic_photo_library), contentDescription = null, Modifier.padding(end = 8.dp))
        Text(stringResource(R.string.scan_choose_photo))
    }
    FilledTonalButton(onClick = pickers.onFile, enabled = isEnabled) {
        Icon(painterResource(R.drawable.ic_folder_open), contentDescription = null, Modifier.padding(end = 8.dp))
        Text(stringResource(R.string.scan_choose_file))
    }
}

/** Whether the system itself has a picker for photos. */
private fun hasPhotoPicker(): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ||
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.R) >= 2

/** The system's own pickers, which give this application nothing but the image that is chosen. */
@Composable
private fun rememberImagePickers(model: ScanViewModel): ImagePickers {
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { image: Uri? ->
        model.endPicking(image)
    }
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { image: Uri? ->
        model.endPicking(image)
    }
    fun pick(launch: () -> Unit) {
        model.startPicking()
        try {
            launch()
        } catch (_: ActivityNotFoundException) {
            model.endPicking(null)
        }
    }
    return ImagePickers(
        onPhoto = {
            // Without a picker of the system, the contract would take that of Google Play services.
            if (!hasPhotoPicker()) pick { file.launch(arrayOf("image/*")) } else pick { photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
        },
        onFile = { pick { file.launch(arrayOf("image/*")) } },
    )
}
