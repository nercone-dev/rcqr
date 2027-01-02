package dev.nercone.rcqr.ui.scan

import android.app.Application
import android.net.Uri
import android.os.SystemClock
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.nercone.rcqr.R
import dev.nercone.rcqr.RCQRApplication
import dev.nercone.rcqr.core.Reading
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.Messages
import java.io.IOException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** What the camera and photos show. Everything here belongs to the main thread. */
class ScanViewModel(application: Application) : AndroidViewModel(application) {
    private val messages: Messages = getApplication<RCQRApplication>().messages
    private val photos = PhotoReader(application)
    private val sights = CodesInSight()

    private val resultState = MutableStateFlow<ScanResult?>(null)
    private val outlineState = MutableStateFlow<Outline?>(null)
    private val codesState = MutableStateFlow<List<LiveCode>>(emptyList())
    private val newsFlow = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val pickingState = MutableStateFlow(false)
    private val readingState = MutableStateFlow(false)

    /** The result that is shown. */
    val result: StateFlow<ScanResult?> = resultState.asStateFlow()

    /** What the camera sees, or saw a moment ago. */
    val codes: StateFlow<List<LiveCode>> = codesState.asStateFlow()

    /** Tells of each code that came in sight. */
    val news: SharedFlow<Unit> = newsFlow.asSharedFlow()

    /** Where the camera sees codes. */
    val outline: StateFlow<Outline?> = outlineState.asStateFlow()

    /** Whether an image is being chosen. */
    val isPicking: StateFlow<Boolean> = pickingState.asStateFlow()

    val isReadingPhoto: StateFlow<Boolean> = readingState.asStateFlow()

    /** Whether the light is to be on whenever the camera is. */
    var isTorchWanted: Boolean = false

    private var reader: FrameReader? = null
    private var fading: Job? = null

    /** What is opened once there is a picture that shows it, or after a while with any. */
    private class Choice(val codes: List<LiveCode>, val place: Int, val until: Long)

    private var wanted: Choice? = null
    private var photo: Job? = null

    /** What reads the frames of the camera from now on. Those of earlier readers that are still on the way are dropped. */
    fun startReading(): FrameReader {
        val next = FrameReader { from, frame ->
            viewModelScope.launch { if (from === reader) onFrame(frame) }
        }
        reader = next
        sights.resume(SystemClock.elapsedRealtime())
        codesState.value = sights.codes
        return next
    }

    /** The camera stops. Nothing that it saw opens a result any more. */
    fun stopReading(reader: FrameReader) {
        reader.close()
        if (this.reader !== reader) return
        this.reader = null
        wanted = null
        fading?.cancel()
        outlineState.value = null
    }

    private fun onFrame(frame: Frame) {
        if (frame.readings.isNotEmpty() || codesState.value.isNotEmpty()) {
            val isNew: Boolean = sights.see(frame.readings, SystemClock.elapsedRealtime())
            codesState.value = sights.codes
            outlineState.value = Outline.ofVisible(sights.codes, frame.width, frame.height)
            if (isNew) newsFlow.tryEmit(Unit)
            watch()
        }
        val choice: Choice = wanted ?: return
        val still: Still = frame.still ?: return
        // Outlines belong to what this very frame shows, and not to where a code was before.
        val codes: List<LiveCode> = choice.codes.map { code ->
            val reading: Reading? = sights.codes.firstOrNull { it.id == code.id }?.reading?.takeIf { it in frame.readings }
            LiveCode(code.id, reading ?: code.reading, isVisible = reading != null)
        }
        if (!codes[choice.place].isVisible && SystemClock.elapsedRealtime() < choice.until) {
            reader?.requestStill()
            return
        }
        wanted = null
        val outline: Outline = Outline.ofVisible(codes, frame.width, frame.height) ?: Outline(FloatArray(0), frame.width, frame.height)
        resultState.value = ScanResult(codes.map { it.reading }, still.with(outline), choice.place)
            // It was felt when it came in sight.
            .apply { isAnnounced = true }
    }

    /** Frames can stop to come, too. Then nothing else takes away what was seen. */
    private fun watch() {
        fading?.cancel()
        fading = viewModelScope.launch {
            delay(CodesInSight.MEMORY)
            sights.see(emptyList(), SystemClock.elapsedRealtime() + 1)
            codesState.value = sights.codes
            outlineState.value = null
        }
    }

    /** Opens the result of a code in sight. */
    fun open(id: Long) {
        val codes: List<LiveCode> = codesState.value
        val place: Int = codes.indexOfFirst { it.id == id }
        if (place < 0) return
        wanted = Choice(codes, place, SystemClock.elapsedRealtime() + PATIENCE)
        reader?.requestStill()
    }

    fun closeResult() {
        resultState.value = null
    }

    fun startPicking() {
        pickingState.value = true
    }

    /** Reads the image that was chosen, if any was. */
    fun endPicking(image: Uri?) {
        pickingState.value = false
        if (image == null) return
        cancelPhoto()
        readingState.value = true
        photo = viewModelScope.launch {
            try {
                show(photos.read(image))
            } catch (_: IOException) {
                end(R.string.scan_image_failed)
            }
        }
    }

    /**
     * Gives up the image that is being read. That counts at once, however long
     * the application it comes from goes on: nothing of it is used any more.
     */
    fun cancelPhoto() {
        photo?.cancel()
        photo = null
        readingState.value = false
    }

    private fun show(found: Photo?) {
        if (found == null) return end(R.string.scan_not_found)
        resultState.value = ScanResult(found.readings, found.still)
        readingState.value = false
    }

    private fun end(problem: Int) {
        readingState.value = false
        messages.show(Message(problem))
    }

    /** The person went to another part of the application: nothing opens there or later. */
    fun leave() {
        cancelPhoto()
        resultState.value = null
        isTorchWanted = false
        // Frames that are still on the way count no more, though the camera stops a little later.
        reader = null
        wanted = null
        fading?.cancel()
        outlineState.value = null
        sights.forget()
        codesState.value = emptyList()
    }

    private companion object {
        /** Milliseconds to wait for a frame that shows what was chosen. */
        const val PATIENCE = 300L
    }
}
