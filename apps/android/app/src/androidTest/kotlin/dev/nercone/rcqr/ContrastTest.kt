package dev.nercone.rcqr

import android.content.Context
import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.nercone.rcqr.ui.theme.DarkColors
import dev.nercone.rcqr.ui.theme.LightColors
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ContrastTest {
    private fun contrast(a: Color, b: Color): Float {
        val (light: Float, dark: Float) = listOf(a.luminance(), b.luminance()).sortedDescending()
        return (light + 0.05f) / (dark + 0.05f)
    }

    /** Every pair of text and background on the screens has what WCAG asks for at level AA. */
    @Test
    fun textsCanBeRead() {
        val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
        val schemes: MutableMap<String, ColorScheme> = mutableMapOf("light" to LightColors, "dark" to DarkColors)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            schemes["dynamic light"] = dynamicLightColorScheme(context)
            schemes["dynamic dark"] = dynamicDarkColorScheme(context)
        }
        for ((name, colors) in schemes) {
            val pairs: List<Pair<Color, Color>> = with(colors) {
                listOf(
                    onSurface to surface,
                    onSurface to surfaceContainer,
                    onSurface to surfaceContainerLow,
                    onSurface to surfaceContainerHigh,
                    onSurfaceVariant to surface,
                    onSurfaceVariant to surfaceContainer,
                    onSurfaceVariant to surfaceContainerLow,
                    primary to surface,
                    error to surfaceContainer,
                    error to surfaceContainerLow,
                    onPrimary to primary,
                    onPrimaryContainer to primaryContainer,
                    onSecondaryContainer to secondaryContainer,
                    onTertiaryContainer to tertiaryContainer,
                    onErrorContainer to errorContainer,
                    inverseOnSurface to inverseSurface,
                    inversePrimary to inverseSurface,
                )
            }
            pairs.forEachIndexed { i, (text, background) ->
                val contrast: Float = contrast(text, background)
                assertTrue("$name, pair $i: $contrast", contrast >= 4.5f)
            }
        }
    }
}
