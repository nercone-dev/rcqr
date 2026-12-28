package dev.nercone.rcqr.ui.create

import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.SymbolColors
import dev.nercone.rcqr.core.SymbolContent

/** What the preview shows. */
sealed interface SymbolState {
    /** There is no text yet. */
    data object Empty : SymbolState

    data class TooLong(val level: ErrorCorrection) : SymbolState

    data object Failed : SymbolState

    data class Ready(val content: SymbolContent, val colors: SymbolColors) : SymbolState
}
