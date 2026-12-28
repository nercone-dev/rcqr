package dev.nercone.rcqr.data

import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.SymbolContent
import java.util.UUID
import kotlinx.serialization.Serializable

/** A code that the person saved. */
@Serializable
data class SavedCode(
    val text: String,
    val palette: Palette,
    val errorCorrection: ErrorCorrection,
    /** When it was saved, in milliseconds since 1970 in UTC. */
    val date: Long,
    val id: String = UUID.randomUUID().toString(),
) {
    /** Whether it is this very code, which is not kept twice. */
    fun isFor(content: SymbolContent): Boolean =
        text == content.text && palette == content.palette && errorCorrection == content.level
}
