package com.koray.tboxtesla.system

import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.service.notification.NotificationListenerService
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Lets DriveDeck access active media sessions after the user enables notification access in Android. */
class MediaListener : NotificationListenerService()

/** What plays right now, for the media card. */
data class NowPlaying(
    val pkg: String,
    val title: String,
    val artist: String,
    val art: ImageBitmap?,
    val playing: Boolean,
    val duration: Long,
    val position: Long,
    val positionAt: Long,
)

/** Follows the active media session of the box and controls it. */
class Media(private val context: Context) {
    private val manager = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as MediaSessionManager
    private val listener = ComponentName(context, MediaListener::class.java)
    private val state = MutableStateFlow<NowPlaying?>(null)
    val now: StateFlow<NowPlaying?> = state
    private val access = MutableStateFlow(false)
    val allowed: StateFlow<Boolean> = access
    private val handler = Handler(Looper.getMainLooper())
    private val sessionsChanged = MediaSessionManager.OnActiveSessionsChangedListener { refresh() }
    private var observing = false
    private var controller: MediaController? = null
    private var artFor: String? = null
    private var art: ImageBitmap? = null

    private val callback = object : MediaController.Callback() {
        override fun onMetadataChanged(metadata: MediaMetadata?) = publish()
        override fun onPlaybackStateChanged(playbackState: PlaybackState?) = publish()
        override fun onSessionDestroyed() = refresh()
    }

    fun openAccessSettings(from: Context): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val details = Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
                .putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, listener.flattenToString())
            if (openSettings(from, details)) return true
        }
        return openSettings(from, Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
    }

    private fun openSettings(from: Context, intent: Intent): Boolean = try {
        from.startActivity(intent)
        true
    } catch (e: ActivityNotFoundException) {
        false
    } catch (e: SecurityException) {
        false
    }

    fun refresh() {
        val sessions = try {
            if (!observing) {
                manager.addOnActiveSessionsChangedListener(sessionsChanged, listener, handler)
                observing = true
            }
            manager.getActiveSessions(listener)
        } catch (e: SecurityException) {
            stop()
            return
        }
        access.value = true
        // the one that plays, else the most recent one
        val pick = sessions.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PLAYING } ?: sessions.firstOrNull()
        if (pick?.sessionToken != controller?.sessionToken) {
            controller?.unregisterCallback(callback)
            controller = pick
            artFor = null
            art = null
            pick?.registerCallback(callback, handler)
        }
        publish()
    }

    fun stop() {
        if (observing) {
            manager.removeOnActiveSessionsChangedListener(sessionsChanged)
            observing = false
        }
        controller?.unregisterCallback(callback)
        controller = null
        artFor = null
        art = null
        access.value = false
        state.value = null
    }

    private fun publish() {
        val c = controller
        val meta = c?.metadata
        if (c == null) {
            state.value = null
            return
        }
        val title = meta?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty()
        val artist = meta?.getString(MediaMetadata.METADATA_KEY_ARTIST) ?: meta?.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST).orEmpty()
        val key = "$title|$artist"
        if (key != artFor) {
            artFor = key
            val bmp: Bitmap? = meta?.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART) ?: meta?.getBitmap(MediaMetadata.METADATA_KEY_ART)
                ?: meta?.getBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON)
            art = bmp?.let { Bitmap.createScaledBitmap(it, 256, 256, true).asImageBitmap() }
        }
        val ps = c.playbackState
        state.value = NowPlaying(
            c.packageName, title, artist, art,
            ps?.state == PlaybackState.STATE_PLAYING,
            meta?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0L,
            ps?.position ?: 0L, ps?.lastPositionUpdateTime ?: 0L,
        )
    }

    fun playPause() {
        val c = controller ?: return
        if (c.playbackState?.state == PlaybackState.STATE_PLAYING) c.transportControls.pause() else c.transportControls.play()
    }

    fun next() = controller?.transportControls?.skipToNext()

    fun previous() = controller?.transportControls?.skipToPrevious()

    /** Asks an app to play something by name, e.g. Spotify "Tarkan". */
    fun playFromSearch(pkg: String?, query: String): Boolean {
        val intent = android.content.Intent(android.provider.MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH)
            .putExtra(android.app.SearchManager.QUERY, query)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        if (pkg != null) intent.setPackage(pkg)
        return try {
            context.startActivity(intent)
            true
        } catch (e: Exception) {
            false
        }
    }
}
