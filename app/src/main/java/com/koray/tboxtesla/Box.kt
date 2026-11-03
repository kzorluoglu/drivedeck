package com.koray.tboxtesla

import android.content.Context
import android.content.Intent
import android.media.AudioManager
import android.net.Uri
import android.provider.Settings
import android.util.Log
import android.view.KeyEvent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import kotlin.coroutines.resume

/** Something the services report to the interface. */
sealed interface BoxEvent {
    data object Paired : BoxEvent
    data object Unpaired : BoxEvent
    /** From the phone page: type "destination" or "note". */
    data class Inbox(val type: String, val text: String) : BoxEvent
    data class MicTest(val on: Boolean) : BoxEvent
    data object TalkKey : BoxEvent
    data object Listening : BoxEvent
    data class VoiceError(val message: String) : BoxEvent
    data class UpdateProgress(val percent: Int) : BoxEvent
    data class UpdateFailed(val message: String) : BoxEvent
}

/**
 * The services of the box in one place: secrets, speech, phone pairing, updates, OBD, volume and the key that
 * starts the assistant. The Java classes are package-private, the interface in the sub packages goes through here.
 */
class Box(private val context: Context) {
    private val secrets = SecretStore(context)
    private val usage = Usage(context)
    private val microphone = Microphone(context, secrets)
    private val cloud = CloudVoice(context, secrets, usage, microphone)
    private val updater = Updater(context)
    private val obd = ObdClient()
    private val mdns = MdnsResponder(context)
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private val _events = MutableSharedFlow<BoxEvent>(extraBufferCapacity = 16, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val events: SharedFlow<BoxEvent> = _events

    /** Android hands silence to the microphone of an app in the background. */
    @Volatile
    var resumed = false

    val keys = TalkKeys(::emit)

    private val pairing = PairingServer(context, secrets, usage, microphone, object : PairingServer.Listener {
        override fun onSaved() {
            loadTalkKey()
            emit(BoxEvent.Paired)
        }

        override fun onMessage(message: JSONObject) {
            emit(BoxEvent.Inbox(message.optString("type"), message.optString("text")))
        }

        override fun onUnpair() {
            clearAssistantData()
            emit(BoxEvent.Unpaired)
        }

        override fun recentKeys(): JSONArray = keys.recent()

        override fun onMicTest(): JSONObject {
            // the car shows that it listens, the driver should talk during the test
            emit(BoxEvent.MicTest(true))
            try {
                return cloud.testMicrophone(resumed)
            } finally {
                emit(BoxEvent.MicTest(false))
            }
        }
    })

    fun emit(event: BoxEvent) {
        _events.tryEmit(event)
    }

    fun start() {
        loadTalkKey()
        // the phone page is always reachable, by IP and as drivedeck.local
        try {
            pairing.start()
        } catch (e: Exception) {
            Log.w("Pairing", "server not started: ${e.message}")
        }
        mdns.start()
    }

    fun stop() {
        pairing.stop()
        mdns.stop()
        obd.disconnect()
        cloud.cancelListening()
        cloud.stopSpeaking(true)
    }

    private fun loadTalkKey() {
        val data = secrets.load()
        keys.code = data.optInt("talkKey", -1)
        keys.mode = data.optString("talkMode", "hold3")
    }

    // pairing and the assistant's account

    /** Link for the QR code on the screen. */
    fun pairingUrl(): String = pairing.start()

    val hasKey: Boolean get() = secrets.publicState().optBoolean("hasKey")
    val model: String get() = secrets.publicState().optString("model", SecretStore.DEFAULT_MODEL)

    fun clearAssistantData() {
        secrets.clear()
        android.webkit.CookieManager.getInstance().removeAllCookies(null)
    }

    /**
     * Chat completion against OpenRouter with the model chosen on the phone. Returns the response body, throws with
     * a readable message otherwise.
     */
    suspend fun chat(request: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val key = secrets.openRouterKey()
        if (key.isEmpty()) {
            throw IllegalStateException("Kein OpenRouter Schlüssel, bitte koppeln")
        }
        request.put("model", model)
        request.put("usage", JSONObject().put("include", true))
        val http = URL("https://openrouter.ai/api/v1/chat/completions").openConnection() as HttpURLConnection
        http.connectTimeout = 15000
        http.readTimeout = 90000
        http.requestMethod = "POST"
        http.doOutput = true
        http.setRequestProperty("Authorization", "Bearer $key")
        http.setRequestProperty("Content-Type", "application/json")
        http.setRequestProperty("X-Title", "DriveDeck")
        http.outputStream.use { it.write(request.toString().toByteArray()) }
        val status = http.responseCode
        val body = (if (status < 400) http.inputStream else http.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
        if (status >= 400) {
            throw IllegalStateException(CloudVoice.reason(status, body))
        }
        usage.addChat(body)
        JSONObject(body)
    }

    // speech

    val voiceReady: Boolean get() = cloud.available()

    /** Records until the driver stops talking and returns the text. Needs the microphone permission. */
    suspend fun listen(languageTag: String): String = suspendCancellableCoroutine { cont ->
        cont.invokeOnCancellation { cloud.cancelListening() }
        cloud.listen(languageTag, { emit(BoxEvent.Listening) }) { json ->
            val result = JSONObject(json)
            if (cont.isActive) {
                if (result.has("error")) {
                    cont.resumeWith(Result.failure(IllegalStateException(result.optString("error"))))
                } else {
                    cont.resume(result.optString("text"))
                }
            }
        }
    }

    fun finishListening() = cloud.finishListening()

    fun cancelListening() = cloud.cancelListening()

    fun speak(text: String, languageTag: String) {
        if (text.isBlank()) {
            return
        }
        if (!cloud.available()) {
            emit(BoxEvent.VoiceError(CloudVoice.text(languageTag, "nokey")))
            return
        }
        cloud.speak(text, languageTag) { emit(BoxEvent.VoiceError(it)) }
    }

    fun stopSpeaking() = cloud.stopSpeaking(true)

    // volume of the music stream

    val maxVolume: Int get() = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
    var volume: Int
        get() = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
        set(value) = audio.setStreamVolume(AudioManager.STREAM_MUSIC, value.coerceIn(0, maxVolume), 0)

    // updates from the GitHub releases

    val version: String get() = try { updater.installedVersion() } catch (e: Exception) { "" }

    /** {available, current, version, url, size, notes} */
    suspend fun checkUpdate(): JSONObject = withContext(Dispatchers.IO) { JSONObject(updater.check()) }

    /** False when Android first has to allow installing, the settings page is opened then. */
    suspend fun installUpdate(url: String): Boolean {
        if (!updater.mayInstall()) {
            context.startActivity(
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            )
            return false
        }
        withContext(Dispatchers.IO) { updater.install(url) { emit(BoxEvent.UpdateProgress(it)) } }
        return true
    }

    // OBD adapter over Bluetooth

    fun obdDevices(): JSONArray = JSONArray(obd.devices())

    fun obdConnect(address: String) = obd.connect(address)

    fun obdDisconnect() = obd.disconnect()

    /** {status, connected, speed?, rpm?, coolant?, fuel?} */
    fun obdState(): JSONObject = JSONObject(obd.state())
}

/**
 * The assistant starts with a key, the screen of the car is not touch-sensitive. Which key and how is set on the
 * phone page: by default holding any key (but volume) for 3 seconds. A voice or search key always works with a
 * short press. The last keys are kept for the phone page, to find out what the buttons of the car send.
 */
class TalkKeys(private val emit: (BoxEvent) -> Unit) {
    @Volatile
    var code = -1

    @Volatile
    var mode = "hold3"

    private val handler = android.os.Handler(android.os.Looper.getMainLooper())
    private var heldCodeAtFire = -1
    private val held = Runnable {
        firedOnHold = true
        heldCodeAtFire = heldCode
        emit(BoxEvent.TalkKey)
    }
    private var firedOnHold = false
    private var heldCode = -1
    private var lastShortCode = -1
    private var lastShortAt = 0L
    private val log = ArrayDeque<JSONObject>()

    fun recent(): JSONArray = synchronized(log) { JSONArray(log.toList()) }

    private fun logKey(code: Int, heldMs: Long) {
        synchronized(log) {
            log.addFirst(
                JSONObject().put("code", code).put("name", KeyEvent.keyCodeToString(code).removePrefix("KEYCODE_"))
                    .put("ms", heldMs).put("at", System.currentTimeMillis())
            )
            while (log.size > KEYS_KEPT) {
                log.removeLast()
            }
        }
    }

    /** True when the key only starts the assistant and must not reach the interface. */
    fun handle(event: KeyEvent): Boolean {
        val code = event.keyCode
        if (code == KeyEvent.KEYCODE_VOICE_ASSIST || code == KeyEvent.KEYCODE_ASSIST || code == KeyEvent.KEYCODE_SEARCH) {
            if (event.action == KeyEvent.ACTION_UP) {
                logKey(code, event.eventTime - event.downTime)
                emit(BoxEvent.TalkKey)
            }
            return true
        }
        val volume = code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN || code == KeyEvent.KEYCODE_VOLUME_MUTE
        val chosen = !volume && (this.code < 0 || code == this.code)
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
            heldCode = code
            firedOnHold = false
            if (chosen && mode.startsWith("hold")) {
                handler.removeCallbacks(held)
                handler.postDelayed(held, if (mode == "hold1") 1000 else 3000)
            }
        } else if (event.action == KeyEvent.ACTION_UP) {
            val heldMs = event.eventTime - event.downTime
            logKey(code, heldMs)
            if (code == heldCode) {
                handler.removeCallbacks(held)
                heldCode = -1
            }
            if (chosen && heldMs < SHORT_MS && mode == "press" && this.code >= 0) {
                emit(BoxEvent.TalkKey)
            } else if (chosen && heldMs < SHORT_MS && mode == "double") {
                val now = event.eventTime
                if (code == lastShortCode && now - lastShortAt < DOUBLE_MS) {
                    lastShortCode = -1
                    emit(BoxEvent.TalkKey)
                } else {
                    lastShortCode = code
                    lastShortAt = now
                }
            }
        }
        // a hold that started the assistant does not also click what has the focus
        if (event.action == KeyEvent.ACTION_UP && firedOnHold && code == heldCodeAtFire) {
            firedOnHold = false
            return true
        }
        // a key of its own for the assistant does nothing else
        return chosen && this.code >= 0 && mode == "press"
    }

    private companion object {
        const val DOUBLE_MS = 500L
        const val SHORT_MS = 600L
        const val KEYS_KEPT = 12
    }
}
