package dev.nercone.rcqr.ui.palette

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import dev.nercone.rcqr.R
import dev.nercone.rcqr.RCQRApplication
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.data.Library
import dev.nercone.rcqr.data.SavedPalette
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.Messages
import dev.nercone.rcqr.ui.common.SaveProblem
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json

/** The palette editor, which is open as long as there is a draft. */
class PaletteEditorViewModel(
    application: Application,
    private val state: SavedStateHandle,
) : AndroidViewModel(application) {
    private val library: Library = getApplication<RCQRApplication>().library
    private val messages: Messages = getApplication<RCQRApplication>().messages

    /** What saves or deletes the draft. Nothing else does meanwhile, as the draft is gone afterwards. */
    private var writing: Job? = null
    private val saved: StateFlow<String?> = state.getStateFlow(DRAFT, null)

    val draft: StateFlow<PaletteDraft?> = saved
        .map(::decode)
        .stateIn(viewModelScope, SharingStarted.Eagerly, decode(saved.value))

    /** Who can read the colors of the draft; `null` until that is known. */
    @OptIn(ExperimentalCoroutinesApi::class)
    val readability: StateFlow<Readability?> = draft
        .mapLatest { draft -> draft?.let { RCQR.readability(it.palette) } }
        .flowOn(Dispatchers.Default)
        .stateIn(viewModelScope, SharingStarted.Eagerly, null)

    fun open(draft: PaletteDraft) {
        state[DRAFT] = Json.encodeToString(PaletteDraft.serializer(), draft)
    }

    fun change(change: (PaletteDraft) -> PaletteDraft) {
        // Not that of the flow, which may be a step behind.
        decode(saved.value)?.let { open(change(it)) }
    }

    fun close() {
        state[DRAFT] = null
    }

    /** Saves the draft, gives it to `onSaved` and closes the editor. */
    fun save(onSaved: (SavedPalette) -> Unit) {
        if (writing?.isActive == true) return
        val draft: PaletteDraft = decode(saved.value) ?: return
        val name: String = draft.name.trim().ifEmpty {
            getApplication<Application>().getString(R.string.editor_name_default)
        }
        val palette: SavedPalette = if (draft.id == null) {
            SavedPalette(name, draft.palette)
        } else {
            SavedPalette(name, draft.palette, draft.id)
        }
        writing = viewModelScope.launch {
            try {
                library.update { it.withPalette(palette) }
                onSaved(palette)
                close()
            } catch (error: IOException) {
                messages.show(Message(SaveProblem.text(error)))
            }
        }
    }

    /** Deletes the palette that is edited and closes the editor. */
    fun delete() {
        if (writing?.isActive == true) return
        val id: String = decode(saved.value)?.id ?: return
        writing = viewModelScope.launch {
            try {
                var deleted: IndexedValue<SavedPalette>? = null
                library.update { contents ->
                    deleted = contents.palettes.withIndex().firstOrNull { it.value.id == id }
                    contents.withoutPalette(id)
                }
                close()
                deleted?.let { (place: Int, palette: SavedPalette) ->
                    messages.show(Message(R.string.editor_deleted, palette.name, onUndo = { restore(palette, place) }))
                }
            } catch (error: IOException) {
                messages.show(Message(SaveProblem.text(error)))
            }
        }
    }

    private fun restore(palette: SavedPalette, place: Int) {
        viewModelScope.launch {
            try {
                library.update { it.withPaletteAgain(place, palette) }
            } catch (error: IOException) {
                messages.show(Message(SaveProblem.text(error)))
            }
        }
    }

    private fun decode(text: String?): PaletteDraft? =
        text?.let { Json.decodeFromString(PaletteDraft.serializer(), it) }

    private companion object {
        const val DRAFT = "draft"
    }
}
