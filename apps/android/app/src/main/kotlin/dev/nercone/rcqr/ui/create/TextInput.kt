package dev.nercone.rcqr.ui.create

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R

/** The text of the code. */
@Composable
fun TextInput(text: TextFieldState, modifier: Modifier = Modifier) {
    OutlinedTextField(
        state = text,
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp),
        label = { Text(stringResource(R.string.text)) },
        trailingIcon = if (text.text.isEmpty()) {
            null
        } else {
            {
                IconButton(onClick = text::clearText) {
                    Icon(painterResource(R.drawable.ic_close), stringResource(R.string.text_clear))
                }
            }
        },
        // A capital at the start would change most links.
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None,
            autoCorrectEnabled = false,
        ),
        lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = 5),
        shape = MaterialTheme.shapes.large,
    )
}
