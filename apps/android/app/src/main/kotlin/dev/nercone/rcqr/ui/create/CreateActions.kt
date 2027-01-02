package dev.nercone.rcqr.ui.create

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.nercone.rcqr.core.SymbolContent
import dev.nercone.rcqr.data.ImageExporter
import dev.nercone.rcqr.data.ImageFormat
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.ui.common.SaveButton
import kotlinx.coroutines.launch

/** What can be done with a finished symbol. */
@Composable
fun CreateActions(symbol: SymbolState.Ready?, model: CreateViewModel, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var isPreparing: Boolean by remember { mutableStateOf(false) }
    val library: LibraryState by model.saved.collectAsStateWithLifecycle()
    val content: SymbolContent? = symbol?.content
    val document = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument(ImageFormat.PNG.type),
    ) { place: Uri? -> model.endSaving(place) }

    FlowRow(
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        ShareButton(
            isEnabled = content != null && !isPreparing,
            onShare = { format ->
                if (content == null) return@ShareButton
                isPreparing = true
                scope.launch {
                    val sharing: Intent? = model.sharing(content, format)
                    isPreparing = false
                    if (sharing != null) context.startActivity(sharing)
                }
            },
            onSaveImage = {
                if (content == null) return@ShareButton
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    model.saveImage(content)
                } else {
                    // Without asking for a place, access to all files would be needed.
                    model.startSaving(content)
                    try {
                        document.launch(ImageExporter.name(ImageFormat.PNG))
                    } catch (_: ActivityNotFoundException) {
                        model.cancelSaving()
                    }
                }
            },
        )
        SaveButton(
            isSaved = content != null && model.isSaved(content, library),
            isEnabled = content != null,
            onSave = { if (content != null) model.saveCurrent(content) },
        )
    }
}
