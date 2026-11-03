package com.koray.tboxtesla.ui

import androidx.compose.runtime.compositionLocalOf

/** The language of the interface, the assistant and the speech. */
data class Lang(val code: String) {
    /** BCP 47 tag for speech */
    val tag: String get() = when (code) {
        "tr" -> "tr-TR"
        "en" -> "en-US"
        else -> "de-DE"
    }

    val name: String get() = when (code) {
        "tr" -> "Türkçe"
        "en" -> "English"
        else -> "Deutsch"
    }

    /** German text is the key, see [TRANSLATIONS]. {0}, {1} are filled with [args]. */
    fun t(key: String, vararg args: Any): String {
        val pair = TRANSLATIONS[key]
        val text = when (code) {
            "tr" -> pair?.first
            "en" -> pair?.second
            else -> null
        } ?: key
        return if (args.isEmpty()) text else Regex("""\{(\d+)\}""").replace(text) { m ->
            args.getOrNull(m.groupValues[1].toInt())?.toString() ?: m.value
        }
    }

    fun decimal(n: Double, digits: Int): String {
        val s = "%.${digits}f".format(java.util.Locale.US, n)
        return if (code == "en") s else s.replace('.', ',')
    }

    companion object {
        val ALL = listOf("de", "tr", "en")
    }
}

val LocalLang = compositionLocalOf { Lang("de") }
