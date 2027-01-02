package dev.nercone.rcqr.ui.common

import androidx.annotation.StringRes
import dev.nercone.rcqr.R
import dev.nercone.rcqr.data.NewerLibraryException
import dev.nercone.rcqr.data.UnreadableLibraryException
import java.io.IOException

/** What to tell when something could not be saved. */
object SaveProblem {
    /** All that [text] can give. */
    val TEXTS: Set<Int> = setOf(R.string.saved_newer, R.string.saved_unreadable, R.string.save_failed)

    @StringRes
    fun text(error: IOException): Int = when (error) {
        is NewerLibraryException -> R.string.saved_newer
        is UnreadableLibraryException -> R.string.saved_unreadable
        else -> R.string.save_failed
    }
}
