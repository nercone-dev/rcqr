package dev.nercone.rcqr.data

import java.io.File
import java.io.IOException
import java.nio.charset.CharacterCodingException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** What the person saved, in a JSON file of the application. */
class Library(file: File, private val dispatcher: CoroutineDispatcher = Dispatchers.IO) {
    private val file = AtomicTextFile(file)
    private val mutex = Mutex()
    private val current = MutableStateFlow<LibraryState>(LibraryState.Loading)

    val state: StateFlow<LibraryState> = current.asStateFlow()

    /** Reads the file unless that was done. The [state] tells how it went. */
    suspend fun load(): Unit = withContext(dispatcher) {
        mutex.withLock {
            try {
                loaded()
            } catch (_: IOException) {
                // The state tells.
            }
        }
    }

    /** Changes the contents and writes them. If either fails, nothing changes. */
    @Throws(IOException::class)
    suspend fun update(change: (LibraryContents) -> LibraryContents): Unit = withContext(dispatcher) {
        mutex.withLock {
            val next: LibraryContents = change(loaded())
            file.write(JSON.encodeToString(LibraryContents.serializer(), next))
            current.value = LibraryState.Loaded(next, (current.value as? LibraryState.Loaded)?.damaged)
        }
    }

    /** The person knows about the damaged file. The state has the next one, if there is another. */
    suspend fun forgetDamage(): Unit = withContext(dispatcher) {
        mutex.withLock {
            val state: LibraryState.Loaded = current.value as? LibraryState.Loaded ?: return@withLock
            val damaged: File = state.damaged ?: return@withLock
            current.value = try {
                file.markTold(damaged)
                state.copy(damaged = file.untold())
            } catch (_: IOException) {
                // It is told again the next time.
                state.copy(damaged = null)
            }
        }
    }

    /** The contents, read if they were not yet. What cannot be read is tried again each time. */
    private fun loaded(): LibraryContents {
        (current.value as? LibraryState.Loaded)?.let { return it.contents }
        try {
            val bytes: ByteArray? = file.read()
            val contents: LibraryContents? = if (bytes == null) LibraryContents() else decode(bytes)
            // Only what means nothing is moved. If even that fails, it stays as it is.
            if (contents == null) file.setAside()
            val state = LibraryState.Loaded(contents?.withUniqueIDs() ?: LibraryContents(), file.untold())
            current.value = state
            return state.contents
        } catch (error: IOException) {
            current.value = if (error is NewerLibraryException) LibraryState.Newer else LibraryState.Unreadable
            throw if (error is NewerLibraryException) error else UnreadableLibraryException(error)
        }
    }

    /** `null` for what is no library. */
    private fun decode(bytes: ByteArray): LibraryContents? =
        try {
            val element: JsonElement = JSON.parseToJsonElement(bytes.decodeToString(throwOnInvalidSequence = true))
            val version: Int = element.jsonObject.getValue("version").jsonPrimitive.int
            if (version > LibraryContents.VERSION) throw NewerLibraryException(version)
            require(version == LibraryContents.VERSION) { "Unknown version" }
            JSON.decodeFromJsonElement(LibraryContents.serializer(), element)
        } catch (_: CharacterCodingException) {
            null
        } catch (_: IllegalArgumentException) {
            // SerializationException, too.
            null
        } catch (_: NoSuchElementException) {
            null
        }

    private companion object {
        val JSON: Json = Json { ignoreUnknownKeys = true }
    }
}
