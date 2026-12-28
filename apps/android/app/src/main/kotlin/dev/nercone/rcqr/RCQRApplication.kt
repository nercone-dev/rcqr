package dev.nercone.rcqr

import android.app.Application
import dev.nercone.rcqr.data.Library
import dev.nercone.rcqr.ui.common.Messages

class RCQRApplication : Application() {
    // The name is also in res/xml/data_extraction_rules.xml.
    val library: Library by lazy { Library(filesDir.resolve("library.json")) }

    val messages: Messages = Messages()
}
