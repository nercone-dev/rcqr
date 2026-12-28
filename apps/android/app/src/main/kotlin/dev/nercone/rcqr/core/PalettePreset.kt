package dev.nercone.rcqr.core

/** The palettes of the specification, in the order of the Rust library. */
enum class PalettePreset {
    DARK,
    LIGHT,
    VIVID,
    ;

    val palette: Palette by lazy { Palette.of(RCQRNative.presetPalette(ordinal)) }
}
