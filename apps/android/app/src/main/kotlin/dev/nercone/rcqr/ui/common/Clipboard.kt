package dev.nercone.rcqr.ui.common

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import dev.nercone.rcqr.R

/** Copies a text. Gives whether the person has to be told, which Android 13 and newer do by themselves. */
fun Context.copyText(text: String): Boolean {
    val clipboard: ClipboardManager = getSystemService(ClipboardManager::class.java)
    clipboard.setPrimaryClip(ClipData.newPlainText(getString(R.string.app_name), text))
    return Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
}
