package dev.nercone.rcqr.ui.scan

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetState
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.ui.common.ButtonGrid
import dev.nercone.rcqr.ui.common.SaveButton
import dev.nercone.rcqr.ui.common.TonalButton
import dev.nercone.rcqr.ui.common.VisibleText
import dev.nercone.rcqr.ui.common.WebLink
import dev.nercone.rcqr.ui.common.copyText
import kotlinx.coroutines.launch

/** What a code says, and what can be done with it. Nothing happens by itself. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ResultSheet(
    batch: ScanResult,
    isSaved: (String, ErrorCorrection) -> Boolean,
    onSave: suspend (String, ErrorCorrection) -> Int?,
    onUse: (String) -> Unit,
    onClose: () -> Unit,
) {
    val state: SheetState =
        rememberBottomSheetState(SheetValue.Hidden, enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded))
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = state,
        properties = ModalBottomSheetProperties(
            // The picture behind is dark, and darkened besides.
            isAppearanceLightStatusBars = false,
            isAppearanceLightNavigationBars = BottomSheetDefaults.ContainerColor.luminance() > 0.5f,
        ),
    ) {
        val index = batch.selected
        key(index) {
            if (index == null) {
                Choices(batch)
            } else {
                BackHandler(enabled = batch.readings.size > 1) { batch.select(null) }
                Details(batch, index, isSaved, onSave, onUse)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Choices(batch: ScanResult) {
    Column(Modifier.fillMaxWidth().fillMaxHeight(0.5f).verticalScroll(rememberScrollState())) {
        Text(
            stringResource(R.string.result_choose, batch.readings.size),
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 12.dp).semantics { heading() },
        )
        batch.readings.forEachIndexed { index, reading ->
            ListItem(
                onClick = { batch.select(index) },
                leadingContent = {
                    Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.primary) {
                        Text((index + 1).toString(), modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
                    }
                },
                supportingContent = {
                    val preview = reading.text?.let(VisibleText::of) ?: VisibleText.hex(reading.data)
                    Text(preview.ifEmpty { stringResource(R.string.result_empty) }, maxLines = 2, overflow = TextOverflow.Ellipsis)
                },
            ) {
                Text(stringResource(if (reading.isLayered) R.string.result_rcqr else R.string.result_qr))
            }
        }
    }
}

@Composable
private fun Details(
    batch: ScanResult,
    index: Int,
    isSaved: (String, ErrorCorrection) -> Boolean,
    onSave: suspend (String, ErrorCorrection) -> Int?,
    onUse: (String) -> Unit,
) {
    val result = batch.readings[index]
    val context: Context = LocalContext.current
    val scope = rememberCoroutineScope()
    // Notes at the bottom of the screen would be hidden by the sheet.
    var note: Int? by remember(result) { mutableStateOf(null) }
    val onCopy: (String) -> Unit = { text ->
        note = null
        if (context.copyText(text)) note = R.string.copied
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(start = 24.dp, end = 24.dp, bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        if (batch.readings.size > 1) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = { batch.select(null) }) {
                    Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = null)
                    Text(stringResource(R.string.back))
                }
                Text(stringResource(R.string.result_number, index + 1, batch.readings.size))
            }
        }
        Kind(result)
        val text: String? = result.text
        when {
            text == null -> Bytes(result.data, onCopy)
            text.isEmpty() -> Text(stringResource(R.string.result_empty))
            else -> Content(
                text = text,
                isSaved = isSaved(text, result.errorCorrection),
                onCopy = onCopy,
                onSave = {
                    note = null
                    scope.launch { note = onSave(text, result.errorCorrection) ?: R.string.save_done }
                },
                onUse = { onUse(text) },
                onNoBrowser = { note = R.string.result_no_browser },
            )
        }
        note?.let {
            Text(
                text = stringResource(it),
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                color = if (it in GOOD_NEWS) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}

@Composable
private fun Kind(result: Reading) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = stringResource(if (result.isLayered) R.string.result_rcqr else R.string.result_qr),
            modifier = Modifier.semantics { heading() },
            style = MaterialTheme.typography.headlineSmall,
        )
        Surface(color = MaterialTheme.colorScheme.secondaryContainer, shape = MaterialTheme.shapes.large) {
            Text(
                text = if (result.restored == 0) {
                    stringResource(R.string.result_intact)
                } else {
                    pluralStringResource(R.plurals.result_restored, result.restored, result.restored)
                },
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}

@Composable
private fun Bytes(data: ByteArray, onCopy: (String) -> Unit) {
    val hex: String = remember(data) { VisibleText.hex(data) }
    Text(stringResource(R.string.result_binary))
    Shown(hex, FontFamily.Monospace)
    TonalButton(R.drawable.ic_content_copy, stringResource(R.string.copy)) { onCopy(hex) }
}

@Composable
private fun Content(
    text: String,
    isSaved: Boolean,
    onCopy: (String) -> Unit,
    onSave: () -> Unit,
    onUse: () -> Unit,
    onNoBrowser: () -> Unit,
) {
    val context: Context = LocalContext.current
    Shown(remember(text) { VisibleText.of(text) })
    val link: WebLink? = remember(text) { WebLink.parse(text) }
    if (link != null) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Button(
                onClick = {
                    try {
                        context.startActivity(link.intent())
                    } catch (_: ActivityNotFoundException) {
                        onNoBrowser()
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = null, Modifier.padding(end = 8.dp).size(20.dp))
                Text(stringResource(R.string.result_open))
            }
            Text(
                text = stringResource(R.string.result_opens, link.host),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
    ButtonGrid(
        listOf(
            { TonalButton(R.drawable.ic_content_copy, stringResource(R.string.copy), it) { onCopy(text) } },
            { TonalButton(R.drawable.ic_share, stringResource(R.string.share), it) { context.shareText(text) } },
            { SaveButton(isSaved, isEnabled = true, it, onSave) },
            { TonalButton(R.drawable.ic_qr_code_2, stringResource(R.string.result_use), it) { onUse() } },
        ),
    )
}

@Composable
private fun Shown(text: String, font: FontFamily? = null) {
    SelectionContainer {
        Text(
            text = text,
            modifier = Modifier.heightIn(max = 240.dp).verticalScroll(rememberScrollState()),
            fontFamily = font,
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

/** Only for applications that show pages of any origin. */
private fun WebLink.intent(): Intent =
    Intent(Intent.ACTION_VIEW, url.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)

private fun Context.shareText(text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    startActivity(Intent.createChooser(send, null))
}

/** Notes that are no failures. */
private val GOOD_NEWS: Set<Int> = setOf(R.string.copied, R.string.save_done)
