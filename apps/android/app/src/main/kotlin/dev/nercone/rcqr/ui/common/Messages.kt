package dev.nercone.rcqr.ui.common

import androidx.annotation.StringRes
import dev.nercone.rcqr.R
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.receiveAsFlow

/** A short note at the bottom of the screen, that can offer to undo what it is about. */
class Message(
    @param:StringRes val text: Int,
    vararg val arguments: Any,
    val onUndo: (() -> Unit)? = null,
) {
    /** Whether it takes longer to read than a note is shown, so that it waits for an answer instead. */
    val isLong: Boolean
        get() = text == R.string.saved_unreadable || text == R.string.saved_newer
}

/** Notes from anywhere in the application, of which the newest is shown. */
class Messages {
    private val channel = Channel<Message>(Channel.UNLIMITED)

    val flow: Flow<Message> = channel.receiveAsFlow()

    fun show(message: Message) {
        channel.trySend(message)
    }
}
