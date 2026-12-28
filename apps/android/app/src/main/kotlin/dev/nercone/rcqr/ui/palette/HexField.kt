package dev.nercone.rcqr.ui.palette

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.LayoutDirection
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.RGB

/** A color as six hexadecimal digits. What is no color yet changes nothing. */
@Composable
fun HexField(color: RGB, onChange: (RGB) -> Unit, modifier: Modifier = Modifier) {
    var text: String by rememberSaveable { mutableStateOf(color.hex) }
    // The color was changed elsewhere.
    LaunchedEffect(color) { if (RGB.parse(text) != color) text = color.hex }
    val isError: Boolean = RGB.parse(text) == null
    // Digits run from left to right in every script, and the sign stands before them.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        OutlinedTextField(
            value = text,
            onValueChange = {
                text = it.take(LENGTH)
                RGB.parse(text)?.let(onChange)
            },
            modifier = modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.editor_hex)) },
            prefix = { if (!text.startsWith('#')) Text("#") },
            supportingText = if (isError) { { Text(stringResource(R.string.editor_hex_error)) } } else null,
            isError = isError,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.Characters,
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.Ascii,
            ),
            singleLine = true,
            shape = MaterialTheme.shapes.large,
        )
    }
}

/** Six digits, and the sign that some write before them. */
private const val LENGTH = 7
