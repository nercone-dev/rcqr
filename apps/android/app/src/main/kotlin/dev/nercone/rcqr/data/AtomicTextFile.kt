package dev.nercone.rcqr.data

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.NoSuchFileException
import java.nio.file.StandardCopyOption

/** A small file that is replaced as a whole: a crash leaves the old contents or the new ones. */
class AtomicTextFile(private val file: File) {
    /** `null` if nothing was written yet. Throws [IOException] if there is something that cannot be read. */
    fun read(): ByteArray? =
        try {
            Files.readAllBytes(file.toPath())
        } catch (_: NoSuchFileException) {
            null
        }

    fun write(text: String) {
        val next = File(file.path + ".new")
        FileOutputStream(next).use { stream ->
            stream.write(text.toByteArray())
            stream.fd.sync()
        }
        Files.move(next.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    }

    /** Puts contents that mean nothing aside under a new name, so that writing destroys neither them nor earlier ones. Gives the new place. */
    fun setAside(): File {
        val place: File = places().first { !it.exists() }
        Files.move(file.toPath(), place.toPath())
        return place
    }

    /** The latest of the files put aside that nobody was told about, also if that was in an earlier process. */
    fun untold(): File? = places().takeWhile(File::exists).lastOrNull { !mark(it).exists() }

    /** Remembers that the person was told about a file put aside. */
    fun markTold(place: File) {
        mark(place).createNewFile()
    }

    private fun places(): Sequence<File> = generateSequence(1) { it + 1 }.map { File("${file.path}.damaged$it") }

    private fun mark(place: File): File = File("${place.path}.told")
}
