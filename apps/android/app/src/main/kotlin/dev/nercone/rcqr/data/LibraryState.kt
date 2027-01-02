package dev.nercone.rcqr.data

import java.io.File
import java.io.IOException

/** What is known about what was saved. */
sealed interface LibraryState {
    /** It was not read yet. */
    data object Loading : LibraryState

    /**
     * @property damaged what the file became if it meant nothing, so that the library
     *   is a new one. Known until the person was told, also if the application ends before.
     */
    data class Loaded(val contents: LibraryContents, val damaged: File? = null) : LibraryState

    /** The file is there, but cannot be read now. Nothing is written over it. */
    data object Unreadable : LibraryState

    /** A later version of the application wrote the file. Nothing is written over it. */
    data object Newer : LibraryState
}

/** The file was written by a later version of the application. */
class NewerLibraryException(version: Int) : IOException("The library has the unknown version $version")

/** The file is there, but cannot be read or put aside now. */
class UnreadableLibraryException(cause: IOException) : IOException(cause)
