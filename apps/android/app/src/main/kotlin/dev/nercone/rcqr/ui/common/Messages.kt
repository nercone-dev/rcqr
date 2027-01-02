package dev.nercone.rcqr.ui.common

import androidx.annotation.StringRes
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.receiveAsFlow

/** A short note at the bottom of the screen, that can offer to undo what it is about. */
class Message(
    @param:StringRes val text: Int,
    vararg val arguments: Any,
    val onUndo: (() -> Unit)? = null,
) {
    /** Whether it has to be read, so that it waits for an answer instead of vanishing. */
    val isProblem: Boolean
        get() = text in SaveProblem.TEXTS
}

/** Notes from anywhere in the application, of which the newest is shown. */
class Messages {
    private val channel = Channel<Message>(Channel.UNLIMITED)

    val flow: Flow<Message> = channel.receiveAsFlow()

    fun show(message: Message) {
        channel.trySend(message)
    }
}
