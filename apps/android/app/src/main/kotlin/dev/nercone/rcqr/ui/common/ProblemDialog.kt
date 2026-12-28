package dev.nercone.rcqr.ui.common

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.nercone.rcqr.R

/** Tells why nothing could be saved, for as long as it takes to read it. */
@Composable
fun ProblemDialog(text: String, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.ok)) } },
        text = { Text(text) },
    )
}
