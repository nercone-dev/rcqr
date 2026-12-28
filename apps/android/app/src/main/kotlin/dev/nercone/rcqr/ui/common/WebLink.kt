package dev.nercone.rcqr.ui.common

import android.icu.text.IDNA
import java.util.Locale

/** A link to a page, as only those may be opened from a code of unknown origin. */
class WebLink private constructor(
    /** In ASCII, with everything that is not allowed in a link written with escapes. */
    val url: String,
    /** The server that is really asked, which the beginning of a link can disguise. */
    val host: String,
) {
    companion object {
        private val LINK = Regex("(https?)://([^/?#]*)(.*)", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL))
        private val SERVER = Regex("(?:(.*)@)?(\\[[0-9A-Fa-f:.]+]|[^:\\[\\]]+)(?::(\\d{0,5}))?")
        private val NAMES: IDNA = IDNA.getUTS46Instance(
            IDNA.NONTRANSITIONAL_TO_ASCII or IDNA.CHECK_BIDI or IDNA.CHECK_CONTEXTJ or IDNA.USE_STD3_RULES,
        )

        /** What may stand in a path, a query or a fragment besides letters and digits. */
        private const val ALLOWED = "-._~!$&'()*+,;=:@/?"

        /** `null` for whatever is no complete HTTP or HTTPS link. */
        fun parse(text: String): WebLink? {
            val link: String = text.trim()
            // What is shown would not be what is opened.
            if (!VisibleText.isPlain(link) || link.any(Char::isISOControl)) return null
            val (scheme: String, server: String, rest: String) = LINK.matchEntire(link)?.destructured ?: return null
            // Browsers take a backslash for a slash, so what follows it would not be the server.
            if (server.any { it.isWhitespace() || it == '\\' }) return null
            val (user: String, name: String, port: String) = SERVER.matchEntire(server)?.destructured ?: return null
            if (port.isNotEmpty() && port.toInt() > 65_535) return null
            val host: String = if (name.startsWith('[')) name else ascii(name) ?: return null
            val url: String = buildString {
                append(scheme.lowercase(Locale.ROOT)).append("://")
                if (user.isNotEmpty()) append(escaped(user, "")).append('@')
                append(host)
                if (port.isNotEmpty()) append(':').append(port)
                // Only the first of these signs begins the fragment.
                val fragment: Int = rest.indexOf('#')
                append(escaped(if (fragment < 0) rest else rest.substring(0, fragment), ALLOWED))
                if (fragment >= 0) append('#').append(escaped(rest.substring(fragment + 1), ALLOWED))
            }
            return WebLink(url, host)
        }

        /** The name of a server in ASCII, as some letters of other scripts look like Latin ones. */
        private fun ascii(name: String): String? {
            // Written with escapes, it would say something else than what it leads to.
            if ('%' in name) return null
            val info = IDNA.Info()
            val ascii: String = NAMES.nameToASCII(name, StringBuilder(), info).toString()
            return ascii.takeIf { !info.hasErrors() && it.isNotEmpty() }
        }

        /** With escapes for what is neither an ASCII letter or digit, nor in `allowed`, nor an escape already. */
        private fun escaped(text: String, allowed: String): String = buildString {
            val bytes: ByteArray = text.toByteArray()
            for ((i: Int, byte: Byte) in bytes.withIndex()) {
                val character: Char = (byte.toInt() and 0xFF).toChar()
                val isPlain: Boolean = character in 'a'..'z' || character in 'A'..'Z' || character in '0'..'9' ||
                    character in allowed || (character == '%' && isEscape(bytes, i))
                if (isPlain) append(character) else append("%%%02X".format(Locale.ROOT, byte))
            }
        }

        private fun isEscape(bytes: ByteArray, place: Int): Boolean =
            place + 2 < bytes.size && (1..2).all { Character.digit(bytes[place + it].toInt(), 16) >= 0 }
    }
}
