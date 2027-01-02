package dev.nercone.rcqr.data

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Copies of what is given to other applications, which can only read files.
 * They can read nothing but the one that they are given.
 */
class SharedFiles(private val context: Context) {
    // The name is also in res/xml/file_paths.xml.
    private val directory: File = context.cacheDir.resolve("shared")

    /** What lets the person choose an application to give a file to. */
    @Throws(IOException::class)
    suspend fun sharing(name: String, type: String, contents: ByteArray): Intent = withContext(Dispatchers.IO) {
        clean()
        directory.mkdirs()
        val file: File = directory.resolve(name)
        file.writeBytes(contents)
        val place: Uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        val send = Intent(Intent.ACTION_SEND).apply {
            this.type = type
            putExtra(Intent.EXTRA_STREAM, place)
            clipData = ClipData.newRawUri(null, place)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        Intent.createChooser(send, null)
    }

    /** Deletes what was shared, but for the latest, which another application may still be reading. */
    suspend fun clean(): Unit = withContext(Dispatchers.IO) {
        val now: Long = System.currentTimeMillis()
        // The clock can have been set back since, by much or by little.
        directory.listFiles { file -> file.lastModified() !in now - KEPT..now + KEPT }?.forEach(File::delete)
    }

    private companion object {
        /** An hour in milliseconds. */
        const val KEPT = 60 * 60 * 1000L
    }
}
