package dev.nercone.rcqr.ui.scan

import androidx.annotation.StringRes
import androidx.camera.core.CameraState
import dev.nercone.rcqr.R

/** Why the camera shows nothing. */
enum class CameraProblem(@param:StringRes val text: Int, val canRetry: Boolean) {
    /** There is none. */
    MISSING(R.string.scan_no_camera, false),

    /** CameraX tries again by itself once the other application is done. */
    IN_USE(R.string.scan_in_use, false),
    DISABLED(R.string.scan_disabled, true),
    DO_NOT_DISTURB(R.string.scan_do_not_disturb, true),
    FAILED(R.string.scan_failed, true),
    ;

    companion object {
        /** `null` if the camera works or is about to. */
        fun of(state: CameraState): CameraProblem? = of(state.error?.code)

        fun of(error: Int?): CameraProblem? = when (error) {
            null -> null
            // CameraX is on it.
            CameraState.ERROR_OTHER_RECOVERABLE_ERROR -> null
            CameraState.ERROR_CAMERA_IN_USE, CameraState.ERROR_MAX_CAMERAS_IN_USE -> IN_USE
            CameraState.ERROR_CAMERA_DISABLED -> DISABLED
            CameraState.ERROR_DO_NOT_DISTURB_MODE_ENABLED -> DO_NOT_DISTURB
            else -> FAILED
        }
    }
}
