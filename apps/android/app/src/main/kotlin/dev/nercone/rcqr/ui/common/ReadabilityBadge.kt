package dev.nercone.rcqr.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Readability

/** Tells who can read symbols in the chosen colors. */
@Composable
fun ReadabilityBadge(readability: Readability, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val (text: Int, icon: Int, container: Color) = when (readability) {
        Readability.ALL -> Triple(R.string.readability_all, R.drawable.ic_check, scheme.secondaryContainer)
        Readability.RCQR_ONLY -> Triple(R.string.readability_rcqr, R.drawable.ic_warning, scheme.tertiaryContainer)
        Readability.NONE -> Triple(R.string.readability_none, R.drawable.ic_close, scheme.errorContainer)
    }
    Surface(
        modifier = modifier.semantics { liveRegion = LiveRegionMode.Polite },
        color = container,
        shape = MaterialTheme.shapes.large,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(20.dp))
            Text(stringResource(text), style = MaterialTheme.typography.labelLarge)
        }
    }
}
