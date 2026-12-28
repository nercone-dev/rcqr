package dev.nercone.rcqr.ui

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import dev.nercone.rcqr.R

/** The parts of the application between which its navigation changes. */
enum class Destination(@param:StringRes val label: Int, @param:DrawableRes val icon: Int, @param:DrawableRes val selectedIcon: Int) {
    CREATE(R.string.create, R.drawable.ic_qr_code_2, R.drawable.ic_qr_code_2),
    SCAN(R.string.scan, R.drawable.ic_qr_code_scanner, R.drawable.ic_qr_code_scanner),
    SAVED(R.string.saved, R.drawable.ic_bookmark, R.drawable.ic_bookmark_filled),
}
