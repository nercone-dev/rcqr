package dev.nercone.rcqr.data

import dev.nercone.rcqr.core.Palette
import java.util.UUID
import kotlinx.serialization.Serializable

/** Colors that the person made. */
@Serializable
data class SavedPalette(
    val name: String,
    val palette: Palette,
    val id: String = UUID.randomUUID().toString(),
)
