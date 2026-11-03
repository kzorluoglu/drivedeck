package com.koray.tboxtesla.data

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONArray

/**
 * Settings of the interface, kept in SharedPreferences and offered as StateFlows so the screen follows changes.
 */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("ui", Context.MODE_PRIVATE)

    inner class Value<T>(private val key: String, initial: T, private val read: (String, T) -> T, private val write: (String, T) -> Unit) {
        private val state = MutableStateFlow(read(key, initial))
        val flow: StateFlow<T> = state
        var value: T
            get() = state.value
            set(v) {
                write(key, v)
                state.value = v
            }
    }

    private fun string(key: String, initial: String) = Value(key, initial,
        { k, d -> prefs.getString(k, d) ?: d }, { k, v -> prefs.edit().putString(k, v).apply() })

    private fun bool(key: String, initial: Boolean) = Value(key, initial,
        { k, d -> prefs.getBoolean(k, d) }, { k, v -> prefs.edit().putBoolean(k, v).apply() })

    private fun long(key: String, initial: Long) = Value(key, initial,
        { k, d -> prefs.getLong(k, d) }, { k, v -> prefs.edit().putLong(k, v).apply() })

    private fun list(key: String, initial: List<String>) = Value(key, initial,
        { k, d ->
            prefs.getString(k, null)?.let { s -> JSONArray(s).let { a -> List(a.length()) { a.getString(it) } } } ?: d
        },
        { k, v -> prefs.edit().putString(k, JSONArray(v).toString()).apply() })

    /** de, tr or en */
    val lang = string("lang", "de")
    /** Apps that need the car parked stay closed above 5 km/h. */
    val driveLock = bool("driveLock", true)
    val autoUpdate = bool("autoUpdate", true)
    /** Package names pinned to the dock, at most [DOCK_MAX]. */
    val dock = list("dock", listOf("com.google.android.apps.maps", "com.spotify.music", "com.google.android.youtube"))
    /** Apps open next to DriveDeck in split screen instead of covering it. */
    val split = bool("split", true)
    /** maps or waze */
    val navApp = string("navApp", "maps")
    /** dark or satellite */
    val mapStyle = string("mapStyle", "dark")
    val carType = string("carType", "concept011")
    val paint = string("paint", "silver")
    val introSeen = bool("introSeen", false)
    val updateSkip = string("updateSkip", "")
    val updateLast = long("updateLast", 0L)
    val migrated = bool("migrated", false)

    companion object {
        const val DOCK_MAX = 6
    }
}
