package dev.nercone.rcqr.ui.scan

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.ui.common.VisibleText

/** A code in a list, with the number that it has in the picture, unless there is no other. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun CodeItem(number: Int?, reading: Reading, onClick: () -> Unit) {
    ListItem(
        onClick = onClick,
        leadingContent = number?.let {
            {
                Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.primary) {
                    Text(it.toString(), modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
                }
            }
        },
        supportingContent = {
            // Each frame of the camera brings the same text again.
            val preview: String = remember(reading.text, if (reading.text == null) reading.data else null) {
                reading.text?.let(VisibleText::of) ?: VisibleText.hex(reading.data)
            }
            Text(preview.ifEmpty { stringResource(R.string.result_empty) }, maxLines = 2, overflow = TextOverflow.Ellipsis)
        },
    ) {
        Text(stringResource(if (reading.isLayered) R.string.result_rcqr else R.string.result_qr))
    }
}
