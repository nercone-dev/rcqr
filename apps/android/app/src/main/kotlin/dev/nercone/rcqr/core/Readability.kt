package dev.nercone.rcqr.core

/** Who can be expected to read symbols in the colors of a palette, in the order of the Rust library. */
enum class Readability {
    /** Nobody: the colors cannot be told apart. */
    NONE,

    /** Only readers of RCQR. */
    RCQR_ONLY,

    /** Ordinary QR code readers, too. */
    ALL,
}
