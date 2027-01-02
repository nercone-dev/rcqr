package dev.nercone.rcqr.data

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.annotation.RequiresApi
import dev.nercone.rcqr.core.RCQR
import dev.nercone.rcqr.core.SymbolContent
import java.io.IOException
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Gives images of symbols to other applications. Whatever fails is an [IOException], and leaves no new image behind. */
class ImageExporter(context: Context, private val resolver: ContentResolver = context.contentResolver) {
    private val files = SharedFiles(context)

    /**
     * Writes a PNG image to a document that the person chose the place of. If
     * that fails, a new document is deleted, but never one that was there before.
     */
    suspend fun write(content: SymbolContent, place: Uri): Unit = withContext(Dispatchers.IO) {
        val isNew: Boolean = isEmpty(place)
        ProviderCalls.runOrUndo(undo = { if (isNew) DocumentsContract.deleteDocument(resolver, place) }) {
            val image: ByteArray = image(content, ImageFormat.PNG)
            open(place).use { it.write(image) }
        }
    }

    /** Whether a document is known to have no contents, as one that was just made. */
    private fun isEmpty(place: Uri): Boolean =
        try {
            ProviderCalls.run {
                resolver.query(place, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                    cursor.moveToFirst() && !cursor.isNull(0) && cursor.getLong(0) == 0L
                } ?: false
            }
        } catch (_: IOException) {
            false
        }

    /** Adds a PNG image to the photos, in the album RCQR. */
    @RequiresApi(Build.VERSION_CODES.Q)
    suspend fun addToPhotos(content: SymbolContent): Unit = withContext(Dispatchers.IO) {
        val image: ByteArray = image(content, ImageFormat.PNG)
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, name(ImageFormat.PNG))
            put(MediaStore.Images.Media.MIME_TYPE, ImageFormat.PNG.type)
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/RCQR")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val place: Uri = ProviderCalls.run { resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) }
            ?: throw IOException("The photos take no new image")
        ProviderCalls.runOrUndo(undo = { resolver.delete(place, null, null) }) {
            open(place).use { it.write(image) }
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(place, values, null, null)
        }
    }

    /** What lets the person choose an application to give an image to. */
    suspend fun sharing(content: SymbolContent, format: ImageFormat): Intent = withContext(Dispatchers.IO) {
        files.sharing(name(format), format.type, image(content, format))
    }

    private fun open(place: Uri) =
        resolver.openOutputStream(place, "wt") ?: throw IOException("The image cannot be written")

    private fun image(content: SymbolContent, format: ImageFormat): ByteArray {
        val (text, palette, level) = content
        val image: ByteArray? = try {
            when (format) {
                ImageFormat.PNG -> RCQR.png(text, palette, level, PNG_SIDE)
                ImageFormat.SVG -> RCQR.svg(text, palette, level)
            }
        } catch (error: RuntimeException) {
            throw IOException(error)
        }
        return image ?: throw IOException("The text does not fit in a symbol")
    }

    companion object {
        /** The least width of a PNG image in pixels. */
        private const val PNG_SIDE = 1024

        /** A name that says when the image was made. */
        fun name(format: ImageFormat): String {
            val time: String = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss-SSS", Locale.ROOT))
            return "RCQR-$time.${format.extension}"
        }
    }
}
