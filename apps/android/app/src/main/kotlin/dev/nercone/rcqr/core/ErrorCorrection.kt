package dev.nercone.rcqr.core

import kotlinx.serialization.Serializable

/** How much damage a symbol survives, from the least to the most. */
@Serializable
enum class ErrorCorrection {
    L,
    M,
    Q,
    H,
}
