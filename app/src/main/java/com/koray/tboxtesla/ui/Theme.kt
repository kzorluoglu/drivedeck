package com.koray.tboxtesla.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** The colours of the web interface, so DriveDeck keeps its look. */
object Palette {
    val bg = Color(0xFF000000)
    val panel = Color(0xFF111214)
    val panel2 = Color(0xFF1C1D21)
    val text = Color(0xFFF2F2F4)
    val muted = Color(0xFF8B8C94)
    val accent = Color(0xFF3E6AE1)
    val danger = Color(0xFFE5484D)
    val ok = Color(0xFF3FB950)
}

@Composable
fun DriveDeckTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Palette.accent,
            background = Palette.bg,
            surface = Palette.panel,
            onSurface = Palette.text,
            onBackground = Palette.text,
        ),
        content = content,
    )
}
