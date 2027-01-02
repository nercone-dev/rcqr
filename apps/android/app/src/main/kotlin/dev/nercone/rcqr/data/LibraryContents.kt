package dev.nercone.rcqr.data

import dev.nercone.rcqr.core.SymbolContent
import java.util.UUID
import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable

/** Everything that was saved: codes with the newest first, palettes with the oldest first. */
@Serializable
data class LibraryContents(
    val codes: List<SavedCode> = emptyList(),
    val palettes: List<SavedPalette> = emptyList(),
    /** That of the file. Whatever an older version of the application would lose needs a new one. */
    @OptIn(ExperimentalSerializationApi::class)
    @EncodeDefault
    val version: Int = VERSION,
) {
    /** Whether exactly this code is saved. */
    fun has(content: SymbolContent): Boolean = codes.any { it.isFor(content) }

    /** With a code in front. The same code is not kept twice. */
    fun withCode(content: SymbolContent, date: Long): LibraryContents {
        val code = SavedCode(content.text, content.palette, content.level, date)
        return copy(codes = listOf(code) + codes.filterNot { it.isFor(content) })
    }

    /** With a palette in the place of the one with its ID, or as the last. */
    fun withPalette(palette: SavedPalette): LibraryContents {
        val place: Int = palettes.indexOfFirst { it.id == palette.id }
        if (place < 0) return copy(palettes = palettes + palette)
        return copy(palettes = palettes.mapIndexed { i, old -> if (i == place) palette else old })
    }

    fun withoutCode(id: String): LibraryContents = copy(codes = codes.filterNot { it.id == id })

    fun withoutPalette(id: String): LibraryContents = copy(palettes = palettes.filterNot { it.id == id })

    /** With a code that was deleted where it was, unless it has come back meanwhile. */
    fun withCodeAgain(place: Int, code: SavedCode): LibraryContents =
        if (codes.any { it.id == code.id || it.isFor(code.content) }) this else copy(codes = codes.withAt(place, code))

    /** With a palette that was deleted where it was, unless it has come back meanwhile. */
    fun withPaletteAgain(place: Int, palette: SavedPalette): LibraryContents =
        if (palettes.any { it.id == palette.id }) this else copy(palettes = palettes.withAt(place, palette))

    /** With new IDs for what has that of something before it. Lists cannot show two with the same. */
    fun withUniqueIDs(): LibraryContents {
        val known: MutableSet<String> = mutableSetOf()
        return copy(
            codes = codes.map { if (known.add(it.id)) it else it.copy(id = UUID.randomUUID().toString()) },
            palettes = palettes.map { if (known.add(it.id)) it else it.copy(id = UUID.randomUUID().toString()) },
        )
    }

    companion object {
        /** The only version so far. */
        const val VERSION: Int = 1
    }
}

/** With an element at a place that may no longer exist. */
internal fun <T> List<T>.withAt(place: Int, element: T): List<T> =
    toMutableList().apply { add(place.coerceIn(0, size), element) }
