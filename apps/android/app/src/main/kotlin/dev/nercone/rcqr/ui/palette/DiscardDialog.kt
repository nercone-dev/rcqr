package dev.nercone.rcqr.ui.palette

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.nercone.rcqr.R

/** Asks before changes are lost. */
@Composable
fun DiscardDialog(onDiscard: () -> Unit, onKeep: () -> Unit) {
    AlertDialog(
        onDismissRequest = onKeep,
        confirmButton = { TextButton(onDiscard) { Text(stringResource(R.string.editor_discard)) } },
        dismissButton = { TextButton(onKeep) { Text(stringResource(R.string.editor_keep)) } },
        title = { Text(stringResource(R.string.editor_discard_title)) },
    )
}
