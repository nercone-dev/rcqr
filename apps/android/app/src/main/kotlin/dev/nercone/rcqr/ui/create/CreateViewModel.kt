package dev.nercone.rcqr.ui.create

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import dev.nercone.rcqr.R
import dev.nercone.rcqr.RCQRApplication
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.PalettePreset
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.Readability
import dev.nercone.rcqr.core.SymbolContent
import dev.nercone.rcqr.data.ImageExporter
import dev.nercone.rcqr.data.ImageFormat
import dev.nercone.rcqr.data.Library
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.data.SavedPalette
import dev.nercone.rcqr.data.SharedFiles
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.Messages
import dev.nercone.rcqr.ui.common.SaveProblem
import java.io.IOException
import java.util.concurrent.CancellationException
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/** The code that is being made. */
class CreateViewModel(application: Application, private val state: SavedStateHandle) : AndroidViewModel(application) {
    private val library: Library = getApplication<RCQRApplication>().library
    private val messages: Messages = getApplication<RCQRApplication>().messages
    private val exporter = ImageExporter(application)

    val text = TextFieldState(state[TEXT] ?: "")

    private val paletteBytes: StateFlow<ByteArray> =
        state.getStateFlow(PALETTE, PalettePreset.DARK.palette.toBytes())

    val palette: StateFlow<Palette> = paletteBytes
        .map(Palette::of)
        .stateIn(viewModelScope, SharingStarted.Eagerly, Palette.of(paletteBytes.value))

    /** Who can read codes in the palette, whatever they say. */
    val readability: StateFlow<Readability> = palette
        .map(RCQR::readability)
        .flowOn(Dispatchers.Default)
        .stateIn(viewModelScope, SharingStarted.Eagerly, Readability.ALL)

    /** The key of the palette that was chosen, as several can have the same colors. */
    val chosenPalette: StateFlow<String?> = state.getStateFlow(CHOSEN, null)

    val level: StateFlow<ErrorCorrection> = state.getStateFlow(LEVEL, ErrorCorrection.M)

    /** What is saved, for [isSaved]. */
    val saved: StateFlow<LibraryState> = library.state

    val palettes: StateFlow<List<SavedPalette>> = library.state
        .map { (it as? LibraryState.Loaded)?.contents?.palettes.orEmpty() }
        .stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    private val content: Flow<SymbolContent> =
        combine(snapshotFlow { text.text.toString() }, palette, level, ::SymbolContent)

    @OptIn(ExperimentalCoroutinesApi::class)
    val symbol: StateFlow<SymbolState> = content
        .mapLatest(::make)
        .flowOn(Dispatchers.Default)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), SymbolState.Empty)

    init {
        viewModelScope.launch { SharedFiles(application).clean() }
        viewModelScope.launch {
            // This is what the system keeps for the time that it stops the application, and no file.
            snapshotFlow { text.text.toString() }.collect { state[TEXT] = it.take(SAVED_LENGTH) }
        }
    }

    /** Uses the colors of a palette with this key, or `null` for colors that are not from one. */
    fun choose(palette: Palette, key: String?) {
        state[CHOSEN] = key
        state[PALETTE] = palette.toBytes()
    }

    fun choose(level: ErrorCorrection) {
        state[LEVEL] = level
    }

    /** Replaces what is being made. */
    fun show(content: SymbolContent) {
        text.setTextAndPlaceCursorAtEnd(content.text)
        choose(content.palette, null)
        choose(content.level)
    }

    fun use(text: String) {
        this.text.setTextAndPlaceCursorAtEnd(text)
    }

    /** Whether exactly this code is saved already. */
    fun isSaved(content: SymbolContent, library: LibraryState): Boolean =
        (library as? LibraryState.Loaded)?.contents?.has(content) == true

    /** Saves a code. Gives the text that tells why that failed, or `null`, and says nothing itself. */
    suspend fun save(content: SymbolContent): Int? {
        // It goes on if whoever asked for it leaves the screen.
        val saving: Deferred<Int?> = viewModelScope.async {
            try {
                library.update { it.withCode(content, System.currentTimeMillis()) }
                null
            } catch (error: IOException) {
                SaveProblem.text(error)
            }
        }
        try {
            return saving.await()
        } catch (error: CancellationException) {
            viewModelScope.launch { saving.await()?.let { messages.show(Message(it)) } }
            throw error
        }
    }

    /** Saves the code that is being made, and says how that went. */
    fun saveCurrent(content: SymbolContent) {
        viewModelScope.launch {
            messages.show(Message(save(content) ?: R.string.save_done))
        }
    }

    /** Adds a PNG image to the photos. */
    @RequiresApi(Build.VERSION_CODES.Q)
    fun saveImage(content: SymbolContent) {
        saveImage(R.string.save_image_done) { exporter.addToPhotos(content) }
    }

    /** Remembers what is to be written while the person chooses a place, as the application can be stopped meanwhile. */
    fun startSaving(content: SymbolContent) {
        state[SAVING_TEXT] = content.text
        state[SAVING_PALETTE] = content.palette.toBytes()
        state[SAVING_LEVEL] = content.level
    }

    /** Writes that as a PNG image to the document that was chosen, if any was. */
    fun endSaving(place: Uri?) {
        val text: String? = state.remove(SAVING_TEXT)
        val palette: ByteArray? = state.remove(SAVING_PALETTE)
        val level: ErrorCorrection? = state.remove(SAVING_LEVEL)
        if (place == null || text == null || palette == null || level == null) return
        val content = SymbolContent(text, Palette.of(palette), level)
        saveImage(R.string.save_image_done_elsewhere) { exporter.write(content, place) }
    }

    /** No application lets the person choose a place. */
    fun cancelSaving() {
        endSaving(null)
        messages.show(Message(R.string.save_failed))
    }

    private fun saveImage(done: Int, save: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                save()
                messages.show(Message(done))
            } catch (_: IOException) {
                messages.show(Message(R.string.save_failed))
            }
        }
    }

    /** What shares an image of the symbol; `null` if that failed, which the person is told. */
    suspend fun sharing(content: SymbolContent, format: ImageFormat): Intent? =
        try {
            exporter.sharing(content, format)
        } catch (_: IOException) {
            messages.show(Message(R.string.failed))
            null
        }

    private fun make(content: SymbolContent): SymbolState {
        if (content.text.isEmpty()) return SymbolState.Empty
        return try {
            val colors = RCQR.colors(content.text, content.palette, content.level)
                ?: return SymbolState.TooLong(content.level)
            SymbolState.Ready(content, colors)
        } catch (_: RuntimeException) {
            SymbolState.Failed
        }
    }

    private companion object {
        const val TEXT = "text"
        const val PALETTE = "palette"
        const val CHOSEN = "chosen"
        const val LEVEL = "level"
        const val SAVING_TEXT = "saving text"
        const val SAVING_PALETTE = "saving palette"
        const val SAVING_LEVEL = "saving level"

        /** More than fits in any code. The system allows little for what outlives the process. */
        const val SAVED_LENGTH = 8_000
    }
}
