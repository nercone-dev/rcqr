package dev.nercone.rcqr.ui.create

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.SplitButtonDefaults
import androidx.compose.material3.SplitButtonLayout
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.data.ImageFormat

/** Shares a PNG image, or does with an image what is chosen from the menu beside it. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ShareButton(
    isEnabled: Boolean,
    onShare: (ImageFormat) -> Unit,
    onSaveImage: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var isOpen: Boolean by rememberSaveable { mutableStateOf(false) }
    val rotation: Float by animateFloatAsState(if (isOpen) 180f else 0f, label = "arrow")
    val formats: String = stringResource(R.string.share_formats)
    Box(modifier) {
        SplitButtonLayout(
            leadingButton = {
                SplitButtonDefaults.LeadingButton(onClick = { onShare(ImageFormat.PNG) }, enabled = isEnabled) {
                    Icon(
                        painterResource(R.drawable.ic_share),
                        contentDescription = null,
                        Modifier.padding(end = 8.dp).size(SplitButtonDefaults.LeadingIconSize),
                    )
                    Text(stringResource(R.string.share))
                }
            },
            trailingButton = {
                SplitButtonDefaults.TrailingButton(
                    checked = isOpen,
                    onCheckedChange = { isOpen = it },
                    modifier = Modifier.semantics { contentDescription = formats },
                    enabled = isEnabled,
                ) {
                    Icon(
                        painterResource(R.drawable.ic_keyboard_arrow_down),
                        contentDescription = null,
                        Modifier.size(SplitButtonDefaults.TrailingIconSize).graphicsLayer { rotationZ = rotation },
                    )
                }
            },
        )
        DropdownMenu(expanded = isOpen, onDismissRequest = { isOpen = false }) {
            val entries: List<Triple<Int, Int, () -> Unit>> = listOf(
                Triple(R.drawable.ic_image, R.string.share_png) { onShare(ImageFormat.PNG) },
                Triple(R.drawable.ic_shapes, R.string.share_svg) { onShare(ImageFormat.SVG) },
                Triple(R.drawable.ic_download, R.string.save_image, onSaveImage),
            )
            for ((icon, label, action) in entries) {
                DropdownMenuItem(
                    text = { Text(stringResource(label)) },
                    onClick = {
                        isOpen = false
                        action()
                    },
                    leadingIcon = { Icon(painterResource(icon), contentDescription = null) },
                )
            }
        }
    }
}
