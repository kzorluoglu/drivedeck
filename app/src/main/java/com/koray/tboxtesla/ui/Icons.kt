package com.koray.tboxtesla.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/** Line icons on a 24 grid, the same SVG paths the web interface drew. */
object Icons {
    private fun line(name: String, vararg paths: String, fill: Boolean = false): ImageVector {
        val b = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
        for (d in paths) {
            val nodes = PathParser().parsePathString(d).toNodes()
            if (fill) {
                b.addPath(nodes, fill = SolidColor(Color.White))
            } else {
                b.addPath(nodes, stroke = SolidColor(Color.White), strokeLineWidth = 1.8f,
                    strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
            }
        }
        return b.build()
    }

    private fun circle(cx: Float, cy: Float, r: Float) =
        "M${cx - r},$cy a$r,$r 0 1,0 ${2 * r},0 a$r,$r 0 1,0 ${-2 * r},0"

    val car = line("car", "M3 15l2-5a3 3 0 0 1 3-2h8a3 3 0 0 1 3 2l2 5v3H3z", circle(7f, 16f, 1.5f), circle(17f, 16f, 1.5f))
    val apps = line("apps", *listOf(6f, 12f, 18f).flatMap { y -> listOf(6f, 12f, 18f).map { x -> circle(x, y, 1.6f) } }.toTypedArray(), fill = true)
    val volume = line("volume", "M4 9h4l5-4v14l-5-4H4z", "M16 9a4 4 0 0 1 0 6")
    val search = line("search", circle(11f, 11f, 7f), "M16 16l5 5")
    val recenter = line("recenter", "M12 3l7 18-7-4-7 4z")
    val left = line("left", "M15 5l-7 7 7 7")
    val right = line("right", "M9 5l7 7-7 7")
    val close = line("close", "M6 6l12 12", "M18 6L6 18")
    val mic = line("mic", "M12 3a3 3 0 0 1 3 3v6a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3z", "M5 11a7 7 0 0 0 14 0", "M12 18v3")
    val music = line("music", "M9 18V5l11-2v13", circle(6f, 18f, 3f), circle(17f, 16f, 3f))
    val play = line("play", "M7 4l13 8-13 8z", fill = true)
    val pause = line("pause", "M6 4h4v16H6z", "M14 4h4v16h-4z", fill = true)
    val next = line("next", "M5 4l10 8-10 8z", "M17 4h2v16h-2z", fill = true)
    val previous = line("previous", "M19 4L9 12l10 8z", "M5 4h2v16H5z", fill = true)
    val dots = line("dots", circle(5f, 12f, 1.8f), circle(12f, 12f, 1.8f), circle(19f, 12f, 1.8f), fill = true)
    val mute = line("mute", "M4 9h4l5-4v14l-5-4H4z", "M16 9l5 6", "M21 9l-5 6")
    val gear = line("gear", circle(12f, 12f, 3f), "M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1")
    val display = line("display", "M3 5h18v11H3z", "M8 20h8", "M12 16v4")
    val phone = line("phone", "M7 2h10v20H7z", "M11 18h2")
    val download = line("download", "M12 3v12", "M7 10l5 5 5-5", "M4 20h16")
    val bolt = line("bolt", "M13 2L4 14h7l-1 8 9-12h-7z")
    val navigation = line("navigation", "M3 11l18-8-8 18-2-8z")
    val globe = line("globe", circle(12f, 12f, 9f), "M3 12h18", "M12 3a14 14 0 0 1 0 18", "M12 3a14 14 0 0 0 0 18")
    val map = line("map", "M3 6l6-3 6 3 6-3v15l-6 3-6-3-6 3z", "M9 3v15", "M15 6v15")
    val up = line("up", "M6 15l6-6 6 6")
    val down = line("down", "M6 9l6 6 6-6")
    val expand = line("expand", "M6 14l6-6 6 6", "M6 19h12")
    val pin = line("pin", "M12 21s-7-6.2-7-11a7 7 0 0 1 14 0c0 4.8-7 11-7 11z", circle(12f, 10f, 2.5f))
}
