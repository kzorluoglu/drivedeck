package com.koray.tboxtesla.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.koray.tboxtesla.Box
import com.koray.tboxtesla.BoxEvent
import com.koray.tboxtesla.DriveDeckApp
import com.koray.tboxtesla.data.Settings
import com.koray.tboxtesla.system.AppEntry
import com.koray.tboxtesla.system.Apps
import com.koray.tboxtesla.system.Gps
import com.koray.tboxtesla.system.Media
import com.koray.tboxtesla.system.Weather
import com.koray.tboxtesla.system.WeatherApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What lies over the map: nothing, the app list with the settings, the car or the phone pairing. */
enum class Sheet { None, Apps, Controls, Update, Music }

/** The menu on the left of the controls panel. */
enum class ControlsPage { Quick, Car, Display, Navigation, Pair, Software, System }

/** State of the screen, shared by all parts of the interface. */
class AppModel(app: Application) : AndroidViewModel(app) {
    val box: Box = (app as DriveDeckApp).box
    val settings: Settings = (app as DriveDeckApp).settings
    val apps = Apps(app)
    val gps = Gps(app)
    val media = Media(app)
    val assistant = com.koray.tboxtesla.assistant.Assistant(this, viewModelScope)
    var controlsPage by mutableStateOf(ControlsPage.Quick)
    var weather by mutableStateOf<Weather?>(null)
        private set
    var obd by mutableStateOf<org.json.JSONObject?>(null)
        private set

    var sheet by mutableStateOf(Sheet.None)
    var installed by mutableStateOf<List<AppEntry>>(emptyList())
        private set
    var toast by mutableStateOf<String?>(null)
        private set
    var volume by mutableStateOf(0)
        private set
    /** Above 5 km/h, set from the GPS. */
    var moving by mutableStateOf(false)
    var locationAllowed by mutableStateOf(allowed(android.Manifest.permission.ACCESS_FINE_LOCATION))
        private set


    init {
        refreshApps()
        if (locationAllowed) gps.start()
        viewModelScope.launch {
            gps.fix.collect { fix -> moving = (fix?.speed ?: 0f) > 5f }
        }
        viewModelScope.launch {
            // weather every 15 minutes, as soon as there is a position
            while (true) {
                val fix = gps.fix.value
                if (fix != null) {
                    weather = runCatching { WeatherApi.now(fix.lat, fix.lng) }.getOrNull() ?: weather
                    delay(15 * 60_000L)
                } else {
                    delay(5_000L)
                }
            }
        }
        viewModelScope.launch {
            while (true) {
                obd = runCatching { box.obdState() }.getOrNull()?.takeIf { it.optBoolean("connected") }
                delay(1000)
            }
        }
        viewModelScope.launch {
            // first look 30 s after the start, then every 6 hours
            delay(30_000)
            while (true) {
                if (settings.autoUpdate.value && !moving) {
                    checkUpdate(manual = false)
                }
                delay(6 * 3600_000L)
            }
        }
        viewModelScope.launch {
            // the car's keys change the volume too, so it is read again from time to time
            while (true) {
                volume = box.volume
                delay(2000)
            }
        }
        viewModelScope.launch {
            box.events.collect { event ->
                when (event) {
                    is BoxEvent.Paired -> show(lang().t("Gekoppelt"))
                    is BoxEvent.TalkKey -> assistant.key()
                    is BoxEvent.Inbox -> inbox(event)
                    is BoxEvent.VoiceError -> show(event.message)
                    is BoxEvent.UpdateProgress -> updatePercent = event.percent
                    is BoxEvent.UpdateFailed -> show(event.message)
                    else -> Unit
                }
            }
        }
    }

    fun lang() = Lang(settings.lang.value)

    private fun allowed(permission: String) =
        getApplication<Application>().checkSelfPermission(permission) == android.content.pm.PackageManager.PERMISSION_GRANTED

    fun permissionsChanged() {
        locationAllowed = allowed(android.Manifest.permission.ACCESS_FINE_LOCATION)
        if (locationAllowed) gps.start()
    }

    override fun onCleared() {
        media.stop()
        super.onCleared()
    }

    /** Something from the phone page: a destination starts the navigation, anything else becomes a note. */
    private fun inbox(event: BoxEvent.Inbox) {
        if (event.type == "destination") {
            com.koray.tboxtesla.assistant.Actions(getApplication(), settings, apps).navigate(event.text)
            show(lang().t("Navigation nach {0}", event.text))
        } else {
            val id = System.currentTimeMillis()
            assistant.notes.add(org.json.JSONObject().put("id", id).put("text", event.text).put("updated", id))
            show(lang().t("Notiz gespeichert"))
        }
    }

    /** DriveDeck to the front. */
    fun home() {
        val app = getApplication<Application>()
        app.startActivity(android.content.Intent(app, com.koray.tboxtesla.MainActivity::class.java)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK or android.content.Intent.FLAG_ACTIVITY_REORDER_TO_FRONT))
    }

    fun openControls(page: ControlsPage = ControlsPage.Quick) {
        controlsPage = page
        sheet = Sheet.Controls
    }

    fun refreshApps() {
        viewModelScope.launch {
            installed = withContext(Dispatchers.Default) { apps.list() }
        }
    }

    fun show(text: String) {
        toast = text
        viewModelScope.launch {
            delay(3500)
            if (toast == text) {
                toast = null
            }
        }
    }

    fun launch(pkg: String) {
        if (!apps.launch(pkg, beside = settings.split.value)) {
            show(lang().t("Nicht gefunden"))
        }
    }

    fun changeVolume(step: Int) {
        box.volume = box.volume + step
        volume = box.volume
    }

    /** Pins an app to the dock or takes it off. */
    fun togglePin(pkg: String) {
        val dock = settings.dock.value
        settings.dock.value = when {
            pkg in dock -> dock - pkg
            dock.size >= Settings.DOCK_MAX -> {
                show(lang().t("Das Dock ist voll"))
                dock
            }
            else -> dock + pkg
        }
    }

    /** The release found by the last check: {available, current, version, url, size, notes}. */
    var update by mutableStateOf<org.json.JSONObject?>(null)
        private set
    var updatePercent by mutableStateOf<Int?>(null)
        private set

    /**
     * Looks for a newer release on GitHub. A manual check always reports, the automatic one only when something
     * new is there that was not skipped.
     */
    suspend fun checkUpdate(manual: Boolean) {
        val l = lang()
        try {
            val result = box.checkUpdate()
            settings.updateLast.value = System.currentTimeMillis()
            val version = result.optString("version")
            if (result.optBoolean("available") && (manual || version != settings.updateSkip.value)) {
                update = result
                sheet = Sheet.Update
            } else if (manual) {
                show(l.t("Die App ist aktuell ({0})", box.version))
            }
        } catch (e: Exception) {
            if (manual) show(l.t("Update-Suche fehlgeschlagen") + ": " + e.message)
        }
    }

    fun installUpdate() {
        val url = update?.optString("url") ?: return
        viewModelScope.launch {
            try {
                updatePercent = 0
                if (box.installUpdate(url)) {
                    show(lang().t("Bestätige die Installation auf dem Bildschirm. Danach die App neu öffnen."))
                }
            } catch (e: Exception) {
                show(lang().t("Update-Suche fehlgeschlagen") + ": " + e.message)
            } finally {
                updatePercent = null
            }
        }
    }

    fun skipUpdate() {
        settings.updateSkip.value = update?.optString("version").orEmpty()
        sheet = Sheet.None
    }

    fun nextLanguage() {
        val all = Lang.ALL
        settings.lang.value = all[(all.indexOf(settings.lang.value) + 1) % all.size]
    }
}
