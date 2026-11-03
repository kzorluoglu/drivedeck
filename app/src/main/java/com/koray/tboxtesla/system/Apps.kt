package com.koray.tboxtesla.system

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.provider.Settings
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap

/** An app of the box that can be started. */
data class AppEntry(val pkg: String, val label: String, val icon: ImageBitmap)

/** The apps installed on the box, for the dock, the app list and the assistant. */
class Apps(private val context: Context) {
    private val pm: PackageManager = context.packageManager

    /** Every app with a launcher entry, sorted by name, DriveDeck itself left out. */
    fun list(): List<AppEntry> {
        val main = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return pm.queryIntentActivities(main, 0)
            .filter { it.activityInfo.packageName != context.packageName }
            .distinctBy { it.activityInfo.packageName }
            .map { info ->
                AppEntry(info.activityInfo.packageName, info.loadLabel(pm).toString(), bitmap(info.loadIcon(pm)))
            }
            .sortedBy { it.label.lowercase() }
    }

    fun installed(pkg: String): Boolean = pm.getLaunchIntentForPackage(pkg) != null

    /**
     * Starts an app. With [beside] it opens next to DriveDeck in split screen, DriveDeck stays visible.
     */
    fun launch(pkg: String, beside: Boolean = false): Boolean {
        val intent = pm.getLaunchIntentForPackage(pkg) ?: return false
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (beside) {
            intent.addFlags(Intent.FLAG_ACTIVITY_LAUNCH_ADJACENT or Intent.FLAG_ACTIVITY_MULTIPLE_TASK)
        }
        context.startActivity(intent)
        return true
    }

    /** Best match for a spoken app name, e.g. "spotify" or "youtube musik". */
    fun find(name: String): AppEntry? {
        val wanted = name.lowercase().trim()
        val all = list()
        return all.firstOrNull { it.label.lowercase() == wanted }
            ?: all.firstOrNull { it.label.lowercase().startsWith(wanted) }
            ?: all.firstOrNull { it.label.lowercase().contains(wanted) }
            ?: all.firstOrNull { wanted.contains(it.label.lowercase()) }
    }

    /** "settings": the Android settings, "launcher": the home screen the box came with. */
    fun openSystem(which: String): Boolean {
        val intent = when (which) {
            "settings" -> Intent(Settings.ACTION_SETTINGS)
            "launcher" -> {
                val home = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
                val other = pm.queryIntentActivities(home, 0).firstOrNull { it.activityInfo.packageName != context.packageName }
                    ?: return false
                Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)
                    .setClassName(other.activityInfo.packageName, other.activityInfo.name)
            }
            else -> return false
        }
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        return true
    }

    private fun bitmap(drawable: android.graphics.drawable.Drawable): ImageBitmap {
        val size = 144
        val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, size, size)
        drawable.draw(Canvas(bmp))
        return bmp.asImageBitmap()
    }
}
