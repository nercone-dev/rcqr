package dev.nercone.rcqr.core

/** What a symbol is made of. */
data class SymbolContent(val text: String, val palette: Palette, val level: ErrorCorrection)
