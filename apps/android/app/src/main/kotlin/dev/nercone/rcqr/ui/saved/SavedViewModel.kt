package dev.nercone.rcqr.ui.saved

import android.app.Application
import android.content.Intent
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.nercone.rcqr.R
import dev.nercone.rcqr.RCQRApplication
import dev.nercone.rcqr.data.Library
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.data.SavedCode
import dev.nercone.rcqr.data.SharedFiles
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.Messages
import dev.nercone.rcqr.ui.common.SaveProblem
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The codes that were saved. */
class SavedViewModel(application: Application) : AndroidViewModel(application) {
    private val library: Library = getApplication<RCQRApplication>().library
    private val messages: Messages = getApplication<RCQRApplication>().messages

    val state: StateFlow<LibraryState> = library.state

    init {
        load()
    }

    fun load() {
        viewModelScope.launch { library.load() }
    }

    fun forgetDamage() {
        viewModelScope.launch { library.forgetDamage() }
    }

    /** What shares the file that was damaged; `null` if that failed, which the person is told. */
    suspend fun sharing(damaged: File): Intent? =
        try {
            val contents: ByteArray = withContext(Dispatchers.IO) { damaged.readBytes() }
            SharedFiles(getApplication()).sharing(damaged.name, "application/octet-stream", contents)
        } catch (_: IOException) {
            messages.show(Message(R.string.failed))
            null
        }

    fun delete(code: SavedCode) {
        viewModelScope.launch {
            try {
                var place: Int = -1
                library.update { contents ->
                    place = contents.codes.indexOfFirst { it.id == code.id }
                    contents.withoutCode(code.id)
                }
                // A second touch finds nothing to delete.
                if (place >= 0) messages.show(Message(R.string.deleted, onUndo = { restore(code, place) }))
            } catch (error: IOException) {
                messages.show(Message(SaveProblem.text(error)))
            }
        }
    }

    private fun restore(code: SavedCode, place: Int) {
        viewModelScope.launch {
            try {
                library.update { it.withCodeAgain(place, code) }
            } catch (error: IOException) {
                messages.show(Message(SaveProblem.text(error)))
            }
        }
    }
}
