package dev.nercone.rcqr.ui.scan

import android.app.Application
import android.net.Uri
import android.os.SystemClock
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.nercone.rcqr.R
import dev.nercone.rcqr.RCQRApplication
import dev.nercone.rcqr.ui.common.Message
import dev.nercone.rcqr.ui.common.Messages
import java.io.IOException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** What the camera and photos show. Everything here belongs to the main thread. */
class ScanViewModel(application: Application) : AndroidViewModel(application) {
    private val messages: Messages = getApplication<RCQRApplication>().messages
    private val photos = PhotoReader(application)
    private val sightings = Sightings()

    private val resultState = MutableStateFlow<ScanResult?>(null)
    private val stillState = MutableStateFlow<Still?>(null)
    private val outlineState = MutableStateFlow<Outline?>(null)
    private val pickingState = MutableStateFlow(false)
    private val readingState = MutableStateFlow(false)

    /** The result that is shown. */
    val result: StateFlow<ScanResult?> = resultState.asStateFlow()

    /** The picture that the result is from. */
    val still: StateFlow<Still?> = stillState.asStateFlow()

    /** Where the camera sees a code. */
    val outline: StateFlow<Outline?> = outlineState.asStateFlow()

    /** Whether an image is being chosen. */
    val isPicking: StateFlow<Boolean> = pickingState.asStateFlow()

    val isReadingPhoto: StateFlow<Boolean> = readingState.asStateFlow()

    /** Whether the light is to be on whenever the camera is. */
    var isTorchWanted: Boolean = false

    private var reader: FrameReader? = null
    private var fading: Job? = null
    private var photo: Job? = null

    /** What reads the frames of the camera from now on. Those of earlier readers that are still on the way are dropped. */
    fun startReading(): FrameReader {
        val next = FrameReader(sightings) { from, frame ->
            viewModelScope.launch { if (from === reader) onFrame(frame) }
        }
        reader = next
        sightings.resume(SystemClock.elapsedRealtime())
        return next
    }

    /** The camera stops. Nothing that it saw opens a result any more. */
    fun stopReading(reader: FrameReader) {
        if (this.reader !== reader) return
        this.reader = null
        sightings.pause(SystemClock.elapsedRealtime())
        fading?.cancel()
        outlineState.value = null
    }

    private fun onFrame(frame: Frame?) {
        if (frame == null) return
        outlineState.value = frame.outline
        fading?.cancel()
        fading = viewModelScope.launch {
            // A single frame without the code can just be blurred.
            delay(Sightings.OUT_OF_SIGHT)
            outlineState.value = null
        }
        if (frame.still != null && resultState.value == null) {
            stillState.value = frame.still
            resultState.value = ScanResult(frame.reading)
        }
    }

    /** Opens the result of the code in sight, though it was closed before. */
    fun showAgain() {
        sightings.forget()
    }

    fun closeResult() {
        resultState.value?.let { sightings.ignore(it.data) }
        resultState.value = null
        stillState.value = null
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
        stillState.value = found.still
        resultState.value = ScanResult(found.reading)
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
        stillState.value = null
        isTorchWanted = false
        sightings.forget()
    }
}
