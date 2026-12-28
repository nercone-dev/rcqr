package dev.nercone.rcqr.ui.create

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ButtonGroupDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ToggleButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.ErrorCorrection

/** The error correction level, as buttons that belong together. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LevelChooser(level: ErrorCorrection, onSelect: (ErrorCorrection) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            text = stringResource(R.string.error_correction),
            modifier = Modifier.semantics { heading() },
            style = MaterialTheme.typography.titleMedium,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween),
        ) {
            for (option in ErrorCorrection.entries) {
                val description: String = stringResource(R.string.error_correction_level, option.name)
                ToggleButton(
                    checked = option == level,
                    onCheckedChange = { onSelect(option) },
                    modifier = Modifier.weight(1f).semantics {
                        role = Role.RadioButton
                        contentDescription = description
                    },
                    shapes = when (option) {
                        ErrorCorrection.entries.first() -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                        ErrorCorrection.entries.last() -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                        else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
                    },
                ) {
                    Text(option.name)
                }
            }
        }
        Text(
            text = stringResource(
                when (level) {
                    ErrorCorrection.L -> R.string.error_correction_l
                    ErrorCorrection.M -> R.string.error_correction_m
                    ErrorCorrection.Q -> R.string.error_correction_q
                    ErrorCorrection.H -> R.string.error_correction_h
                },
            ),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}
