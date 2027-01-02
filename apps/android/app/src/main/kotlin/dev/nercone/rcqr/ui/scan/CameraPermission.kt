package dev.nercone.rcqr.ui.scan

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.SystemClock
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect

/** Whether the camera may be used, and how to ask for it. */
@Stable
class CameraPermission(
    val isGranted: Boolean,
    /** Whether the system does not ask any more, so that only its settings can change that. */
    val isBlocked: Boolean,
    val ask: () -> Unit,
    val openSettings: () -> Unit,
)

@Composable
fun rememberCameraPermission(): CameraPermission {
    val context: Context = LocalContext.current
    val activity: Activity? = LocalActivity.current
    fun hasReason(): Boolean = activity?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == true
    var isGranted: Boolean by remember { mutableStateOf(context.hasCameraPermission()) }
    var isBlocked: Boolean by rememberSaveable { mutableStateOf(false) }
    var wasInSettings: Boolean by rememberSaveable { mutableStateOf(false) }
    // The activity can be made anew while the question is open.
    var hadReason: Boolean by rememberSaveable { mutableStateOf(false) }
    var asked: Long by rememberSaveable { mutableLongStateOf(0) }
    val request: ManagedActivityResultLauncher<String, Boolean> =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            isGranted = granted
            isBlocked = PermissionAnswer(granted, hadReason, hasReason(), SystemClock.elapsedRealtime() - asked).isFinal
        }
    // It can be changed in the settings meanwhile. If it was not, the question is worth a try again.
    LifecycleResumeEffect(context) {
        isGranted = context.hasCameraPermission()
        if (wasInSettings) {
            wasInSettings = false
            isBlocked = false
        }
        onPauseOrDispose {}
    }
    return CameraPermission(
        isGranted = isGranted,
        isBlocked = isBlocked,
        ask = {
            hadReason = hasReason()
            asked = SystemClock.elapsedRealtime()
            request.launch(Manifest.permission.CAMERA)
        },
        openSettings = {
            wasInSettings = true
            val place: Uri = Uri.fromParts("package", context.packageName, null)
            try {
                context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, place))
            } catch (_: ActivityNotFoundException) {
                // Without that page, asking again is all that is left.
                wasInSettings = false
                isBlocked = false
            }
        },
    )
}

private fun Context.hasCameraPermission(): Boolean =
    ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
