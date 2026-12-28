package dev.nercone.rcqr

import android.icu.lang.UCharacter
import android.icu.lang.UProperty
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.nercone.rcqr.ui.common.VisibleText
import dev.nercone.rcqr.ui.common.WebLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

/** The same cases as in apps/ios/RCQRTests/TextTests.swift, and more. */
@RunWith(AndroidJUnit4::class)
class LinkTest {
    @Test
    fun theServerIsInASCII() {
        val hosts: Map<String, String> = mapOf(
            "https://nercone.dev/a?b=c" to "nercone.dev",
            "HTTP://EXAMPLE.com" to "example.com",
            "https://EXAMPLE.com:8080/" to "example.com",
            // The server is what counts, not the beginning.
            "https://apple.com@evil.example/" to "evil.example",
            "https://apple.com:80@evil.example/" to "evil.example",
            // A Cyrillic letter in front.
            "https://\u0430pple.com/" to "xn--pple-43d.com",
            "https://faß.de/" to "xn--fa-hia.de",
            "https://日本語.jp/" to "xn--wgv71a119e.jp",
            "https://127.0.0.1/" to "127.0.0.1",
            "http://[::1]:80/" to "[::1]",
        )
        for ((text, host) in hosts) assertEquals(text, host, WebLink.parse(text)?.host)
    }

    @Test
    fun whatIsNotAllowedIsWrittenWithEscapes() {
        val urls: Map<String, String> = mapOf(
            " https://nercone.dev/a?b=c#d " to "https://nercone.dev/a?b=c#d",
            "https://example.com/a|b" to "https://example.com/a%7Cb",
            "https://example.com/{a}?q=x y" to "https://example.com/%7Ba%7D?q=x%20y",
            "https://example.com/日#a#b" to "https://example.com/%E6%97%A5#a%23b",
            "https://faß.de:8080?a" to "https://xn--fa-hia.de:8080?a",
            "https://example.com/a\\b" to "https://example.com/a%5Cb",
            "https://example.com/100%?a=%20%zz" to "https://example.com/100%25?a=%20%25zz",
        )
        for ((text, url) in urls) assertEquals(text, url, WebLink.parse(text)?.url)
    }

    @Test
    fun onlyLinksToPagesAreLinks() {
        for (text in listOf(
            "", "nercone.dev", "javascript:alert(1)", "tel:110", "https://", "https:///a", "ftp://example.com/",
            "https://example.com/\u202Egpj", "https://exam\u200Dple.com", "https://exam\uFE0Fple.com",
            "https://example.com/\u200C", "https://example.com/❤\uFE0F", "https://%65vil.example/",
            "see https://example.com", "file:///etc/hosts", "intent://a#Intent;end", "https://a b.example/",
            "https://example.com\\@evil.example", "https://exam_ple.com/", "http://a,b.example/",
            "https://a.example:99999/", "https://-a.example/", "https://a..example/",
            "https://example.com:a/", "https://example.com/\nabc", "https://:80/", "https://@/",
        )) {
            assertNull(text, WebLink.parse(text)?.url)
        }
    }

    /** Unicode promises that the list does not change, and this device has it, too. */
    @Test
    fun everythingThatCanBeIgnoredIsWrittenOut() {
        for (character in 0..0x10FFFF) {
            val isKept: Boolean = character in 0x200C..0x200D || character in 0xFE00..0xFE0F || character in 0xE0100..0xE01EF
            if (isKept || !UCharacter.hasBinaryProperty(character, UProperty.DEFAULT_IGNORABLE_CODE_POINT)) continue
            val text = String(Character.toChars(character))
            assertEquals("\\u{${character.toString(16).uppercase()}}", VisibleText.of(text))
        }
    }
}
