package com.koray.tboxtesla.assistant

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.koray.tboxtesla.ui.AppModel
import com.koray.tboxtesla.ui.Lang
import com.koray.tboxtesla.data.JsonStore
import com.koray.tboxtesla.system.WeatherApi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.URL
import java.net.URLEncoder
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** idle, listening, thinking, speaking or showing an error */
enum class Mood { Idle, Listen, Think, Speak, Error }

/**
 * The assistant of DriveDeck. A key starts it, the driver talks, OpenRouter answers with the model chosen on the
 * phone and calls tools: navigation in Google Maps or Waze, music, YouTube, apps, volume, notes, timers, weather,
 * Gemini. The answer is spoken.
 */
class Assistant(private val model: AppModel, private val scope: CoroutineScope) {
    private val box = model.box
    private val actions = Actions(model.getApplication(), model.settings, model.apps)
    val notes = JsonStore(model.getApplication(), "notes")
    val timers = JsonStore(model.getApplication(), "timers")
    private val history = JsonStore(model.getApplication(), "assistantHistory", 200)

    var mood by mutableStateOf(Mood.Idle)
        private set
    /** What the driver said, shown while the assistant works. */
    var heard by mutableStateOf("")
        private set
    /** The answer or the error, shown under it. */
    var answer by mutableStateOf("")
        private set

    private var job: Job? = null
    private val turns = mutableListOf<JSONObject>()

    init {
        scope.launch {
            // timers ring here, also after a restart of the app
            while (true) {
                val now = System.currentTimeMillis()
                val due = timers.all().filter { it.optLong("at") <= now }
                if (due.isNotEmpty()) {
                    timers.remove { it.optLong("at") <= now }
                    for (t in due) {
                        val text = t.optString("label").ifBlank { lang().t("Timer") }
                        answer = text
                        mood = Mood.Speak
                        box.speak(text, lang().tag)
                        model.show("⏰ $text")
                    }
                }
                delay(1000)
            }
        }
    }

    private fun lang() = Lang(model.settings.lang.value)

    /** The key: start, stop listening early, or stop talking. */
    fun key() {
        when (mood) {
            Mood.Listen -> box.finishListening()
            Mood.Think, Mood.Speak -> cancel()
            else -> start()
        }
    }

    fun cancel() {
        job?.cancel()
        box.cancelListening()
        box.stopSpeaking()
        mood = Mood.Idle
    }

    fun close() {
        cancel()
        heard = ""
        answer = ""
    }

    fun start() {
        job?.cancel()
        job = scope.launch {
            val l = lang()
            try {
                mood = Mood.Listen
                heard = ""
                answer = ""
                val text = box.listen(l.tag).trim()
                if (text.isEmpty()) {
                    mood = Mood.Idle
                    return@launch
                }
                heard = text
                ask(text)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                answer = e.message ?: "?"
                mood = Mood.Error
            }
        }
    }

    private suspend fun ask(text: String) {
        val l = lang()
        mood = Mood.Think
        turns += JSONObject().put("role", "user").put("content", text)
        history.add(JSONObject().put("role", "user").put("text", text).put("at", System.currentTimeMillis()))
        trim()
        repeat(MAX_STEPS) {
            val request = JSONObject()
                .put("messages", JSONArray().put(JSONObject().put("role", "system").put("content", prompt(l))).apply { turns.forEach { put(it) } })
                .put("tools", TOOLS)
                .put("tool_choice", "auto")
                .put("max_tokens", 1200)
            val message = box.chat(request).getJSONArray("choices").getJSONObject(0).getJSONObject("message")
            val calls = message.optJSONArray("tool_calls")
            val stored = JSONObject().put("role", "assistant").put("content", message.optString("content", ""))
            if (calls != null && calls.length() > 0) stored.put("tool_calls", calls)
            turns += stored
            if (calls == null || calls.length() == 0) {
                val reply = message.optString("content").trim().ifEmpty { "…" }
                answer = reply
                history.add(JSONObject().put("role", "assistant").put("text", reply).put("at", System.currentTimeMillis()))
                mood = Mood.Speak
                box.speak(reply, l.tag)
                // a question back is answered by voice right after it was spoken
                if (reply.endsWith("?")) {
                    start()
                } else {
                    scope.launch {
                        delay(12_000)
                        if (mood == Mood.Speak) mood = Mood.Idle
                    }
                }
                return
            }
            for (i in 0 until calls.length()) {
                val call = calls.getJSONObject(i)
                val fn = call.getJSONObject("function")
                val args = runCatching { JSONObject(fn.optString("arguments").ifBlank { "{}" }) }.getOrDefault(JSONObject())
                val result = try {
                    run(fn.getString("name"), args)
                } catch (e: Exception) {
                    JSONObject().put("error", e.message)
                }
                turns += JSONObject().put("role", "tool").put("tool_call_id", call.getString("id")).put("content", result.toString())
            }
        }
        answer = l.t("Zu viele Schritte")
        mood = Mood.Error
    }

    private fun trim() {
        val users = turns.indices.filter { turns[it].optString("role") == "user" }
        if (users.size > KEEP_USER_TURNS) {
            val from = users[users.size - KEEP_USER_TURNS]
            repeat(from) { turns.removeAt(0) }
        }
    }

    private fun ok(done: Boolean) = if (done) JSONObject().put("ok", true) else JSONObject().put("error", "app not available")

    private suspend fun run(name: String, a: JSONObject): JSONObject = withContext(Dispatchers.Main) {
        when (name) {
            "navigate_to" -> ok(actions.navigate(a.getString("destination")))
            "search_places" -> ok(actions.searchPlaces(a.getString("query")))
            "play_music" -> ok(actions.playMusic(a.getString("query"), a.optString("app").ifBlank { null }))
            "media_control" -> {
                when (a.getString("action")) {
                    "next" -> model.media.next()
                    "previous" -> model.media.previous()
                    else -> model.media.playPause()
                }
                JSONObject().put("ok", true)
            }
            "youtube" -> ok(actions.youtube(a.getString("query")))
            "open_app" -> {
                val app = model.apps.find(a.getString("name"))
                if (app == null) JSONObject().put("error", "not installed")
                else {
                    model.launch(app.pkg)
                    JSONObject().put("ok", true).put("opened", app.label)
                }
            }
            "list_apps" -> JSONObject().put("apps", JSONArray(model.installed.map { it.label }))
            "set_volume" -> {
                val max = box.maxVolume
                box.volume = (a.getDouble("percent") / 100.0 * max).toInt()
                JSONObject().put("ok", true).put("volume", box.volume).put("max", max)
            }
            "weather" -> withContext(Dispatchers.IO) { weather(a.optString("place")) }
            "add_note" -> {
                val id = System.currentTimeMillis()
                notes.add(JSONObject().put("id", id).put("text", a.getString("text")).put("updated", id))
                JSONObject().put("ok", true).put("id", id)
            }
            "list_notes" -> JSONObject().put("notes", JSONArray(notes.all().takeLast(30)))
            "delete_note" -> {
                notes.remove { it.optLong("id") == a.getLong("id") }
                JSONObject().put("ok", true)
            }
            "set_timer" -> {
                val at = System.currentTimeMillis() + (a.getDouble("minutes") * 60_000).toLong()
                timers.add(JSONObject().put("id", at).put("at", at).put("label", a.optString("label")))
                JSONObject().put("ok", true).put("rings", SimpleDateFormat("HH:mm", Locale.GERMANY).format(Date(at)))
            }
            "list_timers" -> JSONObject().put("timers", JSONArray(timers.all().map {
                JSONObject().put("id", it.optLong("id")).put("label", it.optString("label"))
                    .put("rings", SimpleDateFormat("HH:mm", Locale.GERMANY).format(Date(it.optLong("at"))))
            }))
            "cancel_timer" -> {
                timers.remove { it.optLong("id") == a.getLong("id") }
                JSONObject().put("ok", true)
            }
            "ask_gemini" -> ok(actions.gemini(a.optString("question")))
            "set_map" -> {
                model.settings.mapStyle.value = if (a.getString("style") == "satellite") "satellite" else "dark"
                JSONObject().put("ok", true)
            }
            "go_home" -> {
                model.home()
                JSONObject().put("ok", true)
            }
            else -> JSONObject().put("error", "unknown tool $name")
        }
    }

    private fun weather(place: String): JSONObject {
        var lat: Double
        var lng: Double
        var label = place
        if (place.isBlank()) {
            val fix = model.gps.fix.value ?: return JSONObject().put("error", "no GPS position")
            lat = fix.lat
            lng = fix.lng
            label = "here"
        } else {
            val found = JSONObject(URL("https://geocoding-api.open-meteo.com/v1/search?count=1&name=" + URLEncoder.encode(place, "UTF-8")).readText())
                .optJSONArray("results")?.optJSONObject(0) ?: return JSONObject().put("error", "place not found")
            lat = found.getDouble("latitude")
            lng = found.getDouble("longitude")
            label = found.optString("name")
        }
        val json = JSONObject(URL("https://api.open-meteo.com/v1/forecast?latitude=$lat&longitude=$lng" +
            "&current=temperature_2m,weather_code,wind_speed_10m&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max,weather_code&forecast_days=3&timezone=auto").readText())
        val current = json.getJSONObject("current")
        return JSONObject().put("place", label)
            .put("now", JSONObject().put("temp", current.getDouble("temperature_2m")).put("sky", WeatherApi.text(current.getInt("weather_code")))
                .put("wind_kmh", current.optDouble("wind_speed_10m")))
            .put("daily", json.getJSONObject("daily"))
    }

    private fun prompt(l: Lang): String {
        val driving = model.moving
        val now = Date()
        val date = SimpleDateFormat("EEEE, d. MMMM yyyy", Locale.forLanguageTag(l.tag)).format(now)
        val time = SimpleDateFormat("HH:mm", Locale.GERMANY).format(now)
        val nowPlaying = model.media.now.value?.let { "${it.title} – ${it.artist}" }
        return when (l.code) {
            "tr" -> listOf(
                "Sen DriveDeck araç ekranındaki asistansın. Kutuda Google Maps, Waze, Spotify, YouTube Music ve YouTube var, onları araçlarla yönetirsin.",
                "Her zaman Türkçe, kısa (en fazla iki cümle) ve Markdown kullanmadan cevap ver. Cevabın sesli okunur.",
                if (driving) "Sürücü ŞU AN SÜRÜYOR: kısa tut." else "Araç duruyor.",
                "Bir yere gitmek istenirse navigate_to kullan. Sadece yer aramak (benzinlik, restoran) için search_places. Müzik için play_music, video için youtube.",
                "Genel bilgi, güncel haberler veya senin bilemeyeceğin şeyler için ask_gemini ile Google Gemini'ye devret.",
                "Ekran dokunmatik değil: sürücünün istediği her şeyi sen yaparsın. Bir şey sorarsan soru işaretiyle bitir, araba hemen dinler.",
                "Sürücü açıkça istemedikçe hiçbir şey silme.",
                "Şu an çalan: ${nowPlaying ?: "hiçbir şey"}.",
                "Bugün $date, saat $time.",
            )
            "en" -> listOf(
                "You are the assistant in the DriveDeck car display. The box has Google Maps, Waze, Spotify, YouTube Music and YouTube, you control them with tools.",
                "Always answer in English, briefly (two sentences at most), without Markdown. Your answer is read aloud.",
                if (driving) "The driver is DRIVING right now: keep it short." else "The car is parked.",
                "To go somewhere use navigate_to. Only to look for places (petrol station, restaurant) use search_places. Music: play_music, videos: youtube.",
                "For general knowledge, current news or anything you cannot know, hand over to Google Gemini with ask_gemini.",
                "The screen is not touch-sensitive: whatever the driver wants, you do it. When you ask something back, end with a question mark, then the car listens right away.",
                "Do not delete anything unless the driver explicitly asked for it.",
                "Now playing: ${nowPlaying ?: "nothing"}.",
                "Today is $date, $time.",
            )
            else -> listOf(
                "Du bist der Assistent im Auto-Display DriveDeck. Auf der Box sind Google Maps, Waze, Spotify, YouTube Music und YouTube, die steuerst du mit Werkzeugen.",
                "Antworte immer auf Deutsch, kurz (höchstens zwei Sätze), ohne Markdown. Deine Antwort wird vorgelesen.",
                if (driving) "Der Fahrer FÄHRT gerade: halte dich kurz." else "Das Fahrzeug steht.",
                "Will der Fahrer irgendwo hin, nutze navigate_to. Nur um Orte zu suchen (Tankstelle, Restaurant) search_places. Musik: play_music, Videos: youtube.",
                "Für Allgemeinwissen, aktuelle Nachrichten oder was du nicht wissen kannst, gib mit ask_gemini an Google Gemini ab.",
                "Der Bildschirm ist nicht berührbar: alles, was der Fahrer will, machst du. Wenn du eine Rückfrage stellst, ende mit einem Fragezeichen, dann hört das Auto sofort zu.",
                "Lösche nichts, ohne dass der Fahrer es ausdrücklich verlangt.",
                "Gerade läuft: ${nowPlaying ?: "nichts"}.",
                "Heute ist $date, $time Uhr.",
            )
        }.joinToString("\n")
    }

    companion object {
        private const val MAX_STEPS = 6
        private const val KEEP_USER_TURNS = 8

        private fun tool(name: String, description: String, vararg params: Triple<String, String, String>, required: List<String> = params.map { it.first }) =
            JSONObject().put("type", "function").put("function", JSONObject()
                .put("name", name).put("description", description)
                .put("parameters", JSONObject().put("type", "object")
                    .put("properties", JSONObject().apply { params.forEach { (n, t, d) -> put(n, JSONObject().put("type", t).put("description", d)) } })
                    .put("required", JSONArray(required))))

        private fun p(name: String, type: String, description: String) = Triple(name, type, description)

        val TOOLS = JSONArray(listOf(
            tool("navigate_to", "Start turn-by-turn navigation to an address or place in the navigation app.", p("destination", "string", "Address or place name, as precise as possible")),
            tool("search_places", "Show places of a kind on the map, e.g. petrol stations or restaurants nearby.", p("query", "string", "What to look for")),
            tool("play_music", "Play a song, artist, album or playlist.", p("query", "string", "What to play"), p("app", "string", "spotify or youtube_music, optional"), required = listOf("query")),
            tool("media_control", "Control what is playing.", p("action", "string", "play_pause, next or previous")),
            tool("youtube", "Search and open a video on YouTube.", p("query", "string", "What to search")),
            tool("open_app", "Open an app of the box by its name.", p("name", "string", "App name")),
            tool("list_apps", "List the installed apps."),
            tool("go_home", "Close the app next to DriveDeck and show the DriveDeck home screen."),
            tool("set_volume", "Set the media volume.", p("percent", "number", "0 to 100")),
            tool("weather", "Current weather and 3 day forecast.", p("place", "string", "Place name, empty for the current position"), required = emptyList()),
            tool("add_note", "Save a note.", p("text", "string", "Text of the note")),
            tool("list_notes", "List the saved notes."),
            tool("delete_note", "Delete a note.", p("id", "number", "id from list_notes")),
            tool("set_timer", "Set a timer or reminder.", p("minutes", "number", "In how many minutes"), p("label", "string", "What it is for"), required = listOf("minutes")),
            tool("list_timers", "List the running timers."),
            tool("cancel_timer", "Cancel a timer.", p("id", "number", "id from list_timers")),
            tool("ask_gemini", "Hand the question over to Google Gemini (opens the Google app).", p("question", "string", "The question, empty to just open Gemini"), required = emptyList()),
            tool("set_map", "Switch the map of DriveDeck.", p("style", "string", "satellite or dark")),
        ))
    }
}
