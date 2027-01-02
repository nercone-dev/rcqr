package dev.nercone.rcqr

import android.content.ContentProvider
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.content.res.AssetFileDescriptor
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.PalettePreset
import dev.nercone.rcqr.core.SymbolContent
import dev.nercone.rcqr.data.ImageExporter
import dev.nercone.rcqr.ui.scan.PhotoReader
import java.io.IOException
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith

/** Other applications that do not behave. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 29)
class ProviderTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val content = SymbolContent("a", PalettePreset.DARK.palette, ErrorCorrection.M)

    private open class Provider : ContentProvider() {
        val deleted: MutableList<Uri> = mutableListOf()

        override fun onCreate(): Boolean = true

        override fun query(uri: Uri, a: Array<out String>?, b: String?, c: Array<out String>?, d: String?): Cursor? = null

        override fun getType(uri: Uri): String? = null

        override fun insert(uri: Uri, values: ContentValues?): Uri? = Uri.withAppendedPath(uri, "1")

        override fun delete(uri: Uri, a: String?, b: Array<out String>?): Int {
            deleted += uri
            return 1
        }

        override fun update(uri: Uri, values: ContentValues?, a: String?, b: Array<out String>?): Int = 1
    }

    @Test
    fun unfinishedImagesAreRemoved() {
        for (failure in listOf(
            IllegalStateException(), IllegalArgumentException(), UnsupportedOperationException(), SecurityException(),
        )) {
            val provider = object : Provider() {
                override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? = throw failure
            }
            val exporter = ImageExporter(context, ContentResolver.wrap(provider))
            assertThrows(IOException::class.java) { runBlocking { exporter.addToPhotos(content) } }
            assertEquals(1, provider.deleted.size)
            assertThrows(IOException::class.java) { runBlocking { exporter.write(content, Uri.parse("content://a/document/1")) } }
        }
    }

    /** The person can choose an image that is there already to be written over. */
    @Test
    fun onlyNewDocumentsAreDeleted() {
        for ((size: Long?, deletions: Int) in listOf(0L to 1, 5L to 0, null to 0)) {
            var calls = 0
            val provider = object : Provider() {
                override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? = throw SecurityException()

                override fun query(uri: Uri, a: Array<out String>?, b: String?, c: Array<out String>?, d: String?): Cursor =
                    MatrixCursor(arrayOf(OpenableColumns.SIZE)).apply { addRow(arrayOf(size)) }

                override fun call(authority: String, method: String, argument: String?, extras: Bundle?): Bundle? {
                    if (method == "android:deleteDocument") calls++
                    return Bundle()
                }
            }
            val exporter = ImageExporter(context, ContentResolver.wrap(provider))
            assertThrows(IOException::class.java) { runBlocking { exporter.write(content, Uri.parse("content://a/document/1")) } }
            assertEquals(deletions, calls)
        }
    }

    @Test
    fun photosThatTakeNothing() {
        val provider = object : Provider() {
            override fun insert(uri: Uri, values: ContentValues?): Uri? = throw IllegalStateException()
        }
        val exporter = ImageExporter(context, ContentResolver.wrap(provider))
        assertThrows(IOException::class.java) { runBlocking { exporter.addToPhotos(content) } }
        assertEquals(0, provider.deleted.size)
    }

    /** An application that fetches an image from a slow network, and never comes to an end. */
    @Test
    fun imagesThatNeverComeCanBeGivenUp() = runBlocking {
        val pipe: Array<ParcelFileDescriptor> = ParcelFileDescriptor.createPipe()
        val provider = object : Provider() {
            override fun openAssetFile(uri: Uri, mode: String, signal: CancellationSignal?): AssetFileDescriptor =
                AssetFileDescriptor(pipe[0], 0, AssetFileDescriptor.UNKNOWN_LENGTH)
        }
        val reader = PhotoReader(context, ContentResolver.wrap(provider))
        val job: Job = launch { reader.read(Uri.parse("content://slow/1")) }
        delay(500)
        withTimeout(5_000) { job.cancelAndJoin() }
        pipe[1].close()
    }
}
