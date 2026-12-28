package dev.nercone.rcqr.ui.create

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.clickable
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.nercone.rcqr.R
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.ui.common.PaletteSwatch

/** A palette to choose. */
@Composable
fun PaletteTile(name: String, palette: Palette, isSelected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val shape = MaterialTheme.shapes.large
    Tile(
        name = name,
        color = if (isSelected) scheme.primary else scheme.onSurface,
        modifier = modifier
            .clip(shape)
            .selectable(selected = isSelected, role = Role.RadioButton, onClick = onClick),
    ) {
        PaletteSwatch(
            palette = palette,
            modifier = Modifier
                .size(72.dp)
                .border(if (isSelected) BorderStroke(3.dp, scheme.primary) else BorderStroke(1.dp, scheme.outlineVariant), shape)
                .padding(if (isSelected) 6.dp else 1.dp)
                .clip(if (isSelected) MaterialTheme.shapes.medium else shape),
        )
    }
}

/** Makes a new palette. */
@Composable
fun NewPaletteTile(onClick: () -> Unit, modifier: Modifier = Modifier) {
    val shape = MaterialTheme.shapes.large
    Tile(
        name = stringResource(R.string.palette_new),
        color = MaterialTheme.colorScheme.onSurface,
        modifier = modifier.clip(shape).clickable(role = Role.Button, onClick = onClick),
    ) {
        Surface(Modifier.size(72.dp), shape, MaterialTheme.colorScheme.surfaceContainerHigh) {
            Box(contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_add), contentDescription = null)
            }
        }
    }
}

@Composable
private fun Tile(name: String, color: Color, modifier: Modifier = Modifier, picture: @Composable () -> Unit) {
    Column(
        modifier = modifier.padding(4.dp).widthIn(min = 80.dp, max = 160.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        picture()
        Text(
            text = name,
            color = color,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.labelLarge,
            textAlign = TextAlign.Center,
        )
    }
}
