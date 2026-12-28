package dev.nercone.rcqr.ui.saved

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.window.DialogProperties
import dev.nercone.rcqr.R

/** Tells that what was saved is damaged, and gives it to the person. */
@Composable
fun DamageDialog(onExport: () -> Unit, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.ok)) } },
        dismissButton = { TextButton(onExport) { Text(stringResource(R.string.export)) } },
        title = { Text(stringResource(R.string.saved_damaged_title)) },
        text = { Text(stringResource(R.string.saved_damaged)) },
        // Too much is lost for this to vanish by a touch beside it.
        properties = DialogProperties(dismissOnClickOutside = false),
    )
}
