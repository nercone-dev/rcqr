package dev.nercone.rcqr.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

/** For Android 11 and older, which take no colors from the wallpaper: those of the layers. */
internal val LightColors: ColorScheme = lightColorScheme(
    primary = Color(0xFF3A5F9B),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD7E3FF),
    onPrimaryContainer = Color(0xFF1F477F),
    secondary = Color(0xFF3B6A4A),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD5E8D8),
    onSecondaryContainer = Color(0xFF223F2C),
    tertiary = Color(0xFF9C4143),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFFFDAD8),
    onTertiaryContainer = Color(0xFF7D2A2D),
    background = Color(0xFFF9F9FC),
    surface = Color(0xFFF9F9FC),
)

internal val DarkColors: ColorScheme = darkColorScheme(
    primary = Color(0xFFABC7FF),
    onPrimary = Color(0xFF0B305F),
    primaryContainer = Color(0xFF254777),
    onPrimaryContainer = Color(0xFFD7E3FF),
    secondary = Color(0xFFA6D0B1),
    onSecondary = Color(0xFF103820),
    secondaryContainer = Color(0xFF2C4A36),
    onSecondaryContainer = Color(0xFFD5E8D8),
    tertiary = Color(0xFFFFB3B1),
    onTertiary = Color(0xFF5F1319),
    tertiaryContainer = Color(0xFF7D2A2D),
    onTertiaryContainer = Color(0xFFFFDAD8),
    background = Color(0xFF111318),
    surface = Color(0xFF111318),
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun RCQRTheme(isDark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val colors: ColorScheme = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            val context = LocalContext.current
            if (isDark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        }
        isDark -> DarkColors
        else -> LightColors
    }
    MaterialExpressiveTheme(colorScheme = colors, motionScheme = MotionScheme.expressive(), content = content)
}
