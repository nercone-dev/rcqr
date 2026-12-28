package dev.nercone.rcqr.ui.palette

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.HSV
import dev.nercone.rcqr.ui.common.toColor
import kotlin.math.roundToInt

/** Changes the hue, saturation and brightness of a color. */
@Composable
fun ColorSliders(color: HSV, onChange: (HSV) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        ColorSlider(
            name = stringResource(R.string.editor_hue),
            value = color.hue,
            limit = 360f,
            shown = "${color.hue.roundToInt()}°",
            track = (0..6).map { HSV(it * 60f, 1f, 1f).toRGB().toColor() },
            onChange = { onChange(color.copy(hue = it)) },
        )
        ColorSlider(
            name = stringResource(R.string.editor_saturation),
            value = color.saturation,
            limit = 1f,
            shown = "${(color.saturation * 100).roundToInt()}%",
            track = listOf(0f, 1f).map { color.copy(saturation = it).toRGB().toColor() },
            onChange = { onChange(color.copy(saturation = it)) },
        )
        ColorSlider(
            name = stringResource(R.string.editor_brightness),
            value = color.brightness,
            limit = 1f,
            shown = "${(color.brightness * 100).roundToInt()}%",
            track = listOf(0f, 1f).map { color.copy(brightness = it).toRGB().toColor() },
            onChange = { onChange(color.copy(brightness = it)) },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ColorSlider(
    name: String,
    value: Float,
    limit: Float,
    shown: String,
    track: List<Color>,
    onChange: (Float) -> Unit,
) {
    val state: SliderState = remember(limit) { SliderState(value, trackRange = 0f..limit) }
    state.value = value
    // The slider begins where lines of text do.
    val isMirrored: Boolean = LocalLayoutDirection.current == LayoutDirection.Rtl
    Column {
        // The slider itself tells screen readers the same.
        Row(Modifier.fillMaxWidth().clearAndSetSemantics {}, horizontalArrangement = Arrangement.SpaceBetween) {
            Text(name, style = MaterialTheme.typography.labelLarge)
            Text(shown, style = MaterialTheme.typography.labelLarge)
        }
        Slider(
            state = state,
            onValueChange = onChange,
            modifier = Modifier.semantics {
                contentDescription = name
                stateDescription = shown
            },
            track = {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(16.dp)
                        .clip(CircleShape)
                        .background(Brush.horizontalGradient(if (isMirrored) track.asReversed() else track)),
                )
            },
        )
    }
}
