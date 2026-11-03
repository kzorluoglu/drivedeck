package com.koray.tboxtesla.data

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** A list of JSON objects in one file of the app, for notes, timers and the assistant's history. */
class JsonStore(context: Context, name: String, private val max: Int = 500) {
    private val file = File(context.filesDir, "$name.json")

    @Synchronized
    fun all(): List<JSONObject> = try {
        val array = JSONArray(file.readText())
        List(array.length()) { array.getJSONObject(it) }
    } catch (e: Exception) {
        emptyList()
    }

    @Synchronized
    fun save(items: List<JSONObject>) {
        val tmp = File(file.path + ".tmp")
        tmp.writeText(JSONArray(items.takeLast(max)).toString())
        tmp.renameTo(file)
    }

    fun add(item: JSONObject) = save(all() + item)

    fun remove(predicate: (JSONObject) -> Boolean) = save(all().filterNot(predicate))
}
