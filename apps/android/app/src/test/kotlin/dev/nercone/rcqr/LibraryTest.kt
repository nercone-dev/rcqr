package dev.nercone.rcqr

import dev.nercone.rcqr.core.ErrorCorrection
import dev.nercone.rcqr.core.Palette
import dev.nercone.rcqr.core.RGB
import dev.nercone.rcqr.core.SymbolContent
import dev.nercone.rcqr.data.Library
import dev.nercone.rcqr.data.LibraryContents
import dev.nercone.rcqr.data.LibraryState
import dev.nercone.rcqr.data.NewerLibraryException
import dev.nercone.rcqr.data.SavedCode
import dev.nercone.rcqr.data.SavedPalette
import dev.nercone.rcqr.data.UnreadableLibraryException
import dev.nercone.rcqr.data.withAt
import java.io.File
import java.io.IOException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class LibraryTest {
    @get:Rule
    val folder: TemporaryFolder = TemporaryFolder()

    private val palette = Palette(RGB(1, 2, 3), RGB(4, 5, 6), RGB(7, 8, 9), RGB(10, 11, 12), RGB(13, 14, 15))
    private val file: File
        get() = folder.root.resolve("library.json")

    private val Library.contents: LibraryContents
        get() = (state.value as LibraryState.Loaded).contents

    private fun code(text: String) = SymbolContent(text, palette, ErrorCorrection.Q)

    private fun LibraryContents.withCode(content: SymbolContent): LibraryContents = withCode(content, 1_700_000_000_000)

    @Test
    fun contentsOutliveTheProcess() = runBlocking {
        val library = Library(file)
        library.load()
        assertEquals(LibraryContents(), library.contents)
        library.update { it.withCode(code("改行\n\"と絵文字🎨")).withPalette(SavedPalette("緑", palette)) }
        library.update { it.withCode(code("second")) }

        val again = Library(file)
        again.load()
        assertEquals(library.contents, again.contents)
        assertEquals(listOf("second", "改行\n\"と絵文字🎨"), again.contents.codes.map { it.text })
        assertEquals(listOf("library.json"), folder.root.list()?.toList())
    }

    @Test
    fun changesFromManyPlacesAreAllKept() = runBlocking {
        val library = Library(file)
        (0..<50).map { i -> async { library.update { it.withCode(code("$i")) } } }.awaitAll()
        val again = Library(file)
        again.load()
        assertEquals((0..<50).map(Int::toString).toSet(), again.contents.codes.map { it.text }.toSet())
    }

    @Test
    fun damagedContentsArePutAside() = runBlocking {
        val damaged: List<ByteArray> = listOf(
            "", "{", "[]", "{}", """{"version":0}""", """{"version":"a"}""", """{"version":1,"codes":[{"text":1}]}""",
            """{"version":1,"palettes":[{"name":"a","palette":{"front":"red"}}]}""",
        ).map(String::toByteArray) + byteArrayOf(-1, -2)
        damaged.forEachIndexed { i, bytes ->
            file.writeBytes(bytes)
            val library = Library(file)
            library.load()
            val place: File = folder.root.resolve("library.json.damaged${i + 1}")
            assertEquals(LibraryState.Loaded(LibraryContents(), place), library.state.value)
            library.update { it.withCode(code("new")) }
            // It is known until the person was told, whatever happens meanwhile.
            assertEquals(place, (library.state.value as LibraryState.Loaded).damaged)
            library.forgetDamage()
            assertEquals(LibraryState.Loaded(library.contents), library.state.value)
            // Those that were put aside before are still there, too.
            for (j in 0..i) {
                assertArrayEquals(damaged[j], folder.root.resolve("library.json.damaged${j + 1}").readBytes())
            }
        }
    }

    /** The application can end before anybody read that something is damaged. */
    @Test
    fun damageIsToldUntilItWasRead() = runBlocking {
        for (bytes in listOf("first", "second")) {
            file.writeText(bytes)
            Library(file).load()
        }
        Library(file).update { it.withCode(code("new")) }
        for (place in listOf(2, 1).map { folder.root.resolve("library.json.damaged$it") }) {
            val library = Library(file)
            library.load()
            assertEquals(place, (library.state.value as LibraryState.Loaded).damaged)
            library.forgetDamage()
        }
        val library = Library(file)
        library.load()
        assertEquals(LibraryState.Loaded(library.contents), library.state.value)
        assertEquals(listOf("new"), library.contents.codes.map { it.text })
        assertEquals("first", folder.root.resolve("library.json.damaged1").readText())
    }

    /** A list that shows two elements with the same ID ends the application. */
    @Test
    fun idsAreUnique() = runBlocking {
        val saved = SavedPalette("a", palette)
        val deleted: LibraryContents = LibraryContents().withPalette(saved).withoutPalette(saved.id)
        assertEquals(emptyList<SavedPalette>(), deleted.palettes)
        // It was saved again before the deletion is undone.
        val again: LibraryContents = deleted.withPalette(saved.copy(name = "b"))
        assertEquals(listOf("b"), again.withPaletteAgain(0, saved).palettes.map { it.name })
        assertEquals(listOf("a"), deleted.withPaletteAgain(5, saved).palettes.map { it.name })

        val contents: LibraryContents = LibraryContents().withCode(code("a")).withCode(code("b"))
        val first: SavedCode = contents.codes[1]
        val without: LibraryContents = contents.withoutCode(first.id)
        assertEquals(listOf("b", "a"), without.withCodeAgain(1, first).codes.map { it.text })
        // The same code is kept only once, whatever its ID is.
        assertEquals(listOf("a", "b"), without.withCode(code("a")).withCodeAgain(1, first).codes.map { it.text })

        // What is in a file of an earlier version is not lost.
        Library(file).update { LibraryContents(codes = listOf(first, first), palettes = listOf(saved, saved.copy(name = "b"))) }
        val library = Library(file)
        library.load()
        assertEquals(listOf("a", "a"), library.contents.codes.map { it.text })
        assertEquals(listOf("a", "b"), library.contents.palettes.map { it.name })
        assertEquals(4, (library.contents.codes.map { it.id } + library.contents.palettes.map { it.id }).toSet().size)
    }

    @Test
    fun whatCannotBeReadIsLeftAlone() = runBlocking {
        // A directory gives an error whoever runs the test, unlike a file without permissions.
        file.mkdir()
        file.resolve("inside").writeText("kept")
        val library = Library(file)
        library.load()
        assertEquals(LibraryState.Unreadable, library.state.value)
        assertThrows(UnreadableLibraryException::class.java) { runBlocking { library.update { it.withCode(code("a")) } } }
        assertEquals(LibraryState.Unreadable, library.state.value)
        assertEquals("kept", file.resolve("inside").readText())
        assertEquals(listOf("library.json"), folder.root.list()?.toList())

        // Once it can be read again, everything is there.
        file.deleteRecursively()
        Library(file).update { it.withCode(code("old")) }
        library.update { it.withCode(code("new")) }
        assertEquals(listOf("new", "old"), library.contents.codes.map { it.text })
    }

    @Test
    fun filesOfLaterVersionsAreLeftAlone() = runBlocking {
        val text = """{"version":2,"codes":{"changed":true}}"""
        file.writeText(text)
        val library = Library(file)
        library.load()
        assertEquals(LibraryState.Newer, library.state.value)
        assertThrows(NewerLibraryException::class.java) { runBlocking { library.update { it.withCode(code("a")) } } }
        assertEquals(text, file.readText())
        assertEquals(listOf("library.json"), folder.root.list()?.toList())
    }

    @Test
    fun filesHaveTheirVersion() = runBlocking {
        Library(file).update { it }
        assertTrue("\"version\":1" in file.readText())
    }

    @Test
    fun whatCannotBeWrittenIsNotShownAsSaved() = runBlocking {
        val library = Library(folder.root.resolve("missing/library.json"))
        library.load()
        assertThrows(IOException::class.java) { runBlocking { library.update { it.withCode(code("a")) } } }
        assertEquals(LibraryContents(), library.contents)
    }

    @Test
    fun theSameCodeIsKeptOnceAndComesFirst() {
        val contents: LibraryContents = LibraryContents().withCode(code("a")).withCode(code("b")).withCode(code("a"))
        assertEquals(listOf("a", "b"), contents.codes.map { it.text })
        assertTrue(contents.has(code("a")))
        val later: LibraryContents = contents.withCode(code("b"), 1_800_000_000_000)
        assertEquals(listOf("b" to 1_800_000_000_000, "a" to 1_700_000_000_000), later.codes.map { it.text to it.date })
        for (other in listOf(
            code("a").copy(level = ErrorCorrection.L),
            code("a").copy(palette = palette.copy(blue = RGB(0, 0, 0))),
            code("A"),
        )) {
            assertFalse(contents.has(other))
            assertEquals(3, contents.withCode(other).codes.size)
        }
    }

    @Test
    fun palettesKeepTheirPlace() {
        val (a: SavedPalette, b: SavedPalette) = listOf(SavedPalette("a", palette), SavedPalette("b", palette))
        val contents: LibraryContents = LibraryContents().withPalette(a).withPalette(b)
        assertEquals(listOf("c", "b"), contents.withPalette(a.copy(name = "c")).palettes.map { it.name })
        assertEquals(listOf("a", "b"), listOf("b").withAt(0, "a"))
        assertEquals(listOf("b", "a"), listOf("b").withAt(9, "a"))
    }
}
