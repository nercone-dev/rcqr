package dev.nercone.rcqr.ui.common

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipAnchorPosition
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R

/** A button with an icon and a text for something that can be done besides the main thing. */
@Composable
fun TonalButton(
    @DrawableRes icon: Int,
    label: String,
    modifier: Modifier = Modifier,
    isEnabled: Boolean = true,
    onClick: () -> Unit,
) {
    FilledTonalButton(onClick, modifier, enabled = isEnabled, contentPadding = ButtonDefaults.ButtonWithIconContentPadding) {
        Icon(painterResource(icon), contentDescription = null, Modifier.padding(end = 8.dp).size(20.dp))
        Text(label)
    }
}

/** Saves a code, or tells that this very code is saved already. */
@Composable
fun SaveButton(isSaved: Boolean, isEnabled: Boolean, modifier: Modifier = Modifier, onSave: () -> Unit) {
    TonalButton(
        icon = if (isSaved) R.drawable.ic_bookmark_filled else R.drawable.ic_bookmark,
        label = stringResource(if (isSaved) R.string.saved else R.string.save),
        modifier = modifier,
        isEnabled = isEnabled && !isSaved,
        onClick = onSave,
    )
}

/** A button with an icon alone, whose name is shown when it is held or pointed at. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun IconAction(@DrawableRes icon: Int, label: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Below),
        tooltip = { PlainTooltip { Text(label) } },
        state = rememberTooltipState(),
        modifier = modifier,
    ) {
        IconButton(onClick) { Icon(painterResource(icon), label) }
    }
}
