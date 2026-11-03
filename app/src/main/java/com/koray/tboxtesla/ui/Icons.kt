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
    val pin = line("pin", "M12 21s-7-6.2-7-11a7 7 0 0 1 14 0c0 4.8-7 11-7 11z", circle(12f, 10f, 2.5f))
}
