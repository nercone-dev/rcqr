package dev.nercone.rcqr.ui.scan

/**
 * An answer to the question for the camera.
 *
 * @property hadReason whether the system wanted the reason explained before, which it does after one refusal.
 * @property hasReason the same after the question.
 * @property milliseconds how long the answer took.
 */
class PermissionAnswer(val isGranted: Boolean, val hadReason: Boolean, val hasReason: Boolean, val milliseconds: Long) {
    /**
     * Whether the system does not ask any more. That is not told by it: after a
     * dialog that was just closed there is no reason to explain either.
     */
    val isFinal: Boolean
        get() = !isGranted && !hasReason && (hadReason || milliseconds < FASTEST)

    private companion object {
        /** Nobody reads the question and answers it so soon. */
        const val FASTEST = 400L
    }
}
