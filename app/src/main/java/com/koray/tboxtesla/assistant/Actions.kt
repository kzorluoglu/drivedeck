package com.koray.tboxtesla.assistant

import android.app.SearchManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import com.koray.tboxtesla.data.Settings
import com.koray.tboxtesla.system.Apps

/**
 * What the assistant does with the other apps of the box: navigation in Google Maps or Waze, music in Spotify or
 * YouTube Music, videos in YouTube, questions to Gemini. Everything through intents, no app needs a key.
 */
class Actions(private val context: Context, private val settings: Settings, private val apps: Apps) {

    private fun start(intent: Intent, pkg: String? = null): Boolean {
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (settings.split.value) {
            intent.addFlags(Intent.FLAG_ACTIVITY_LAUNCH_ADJACENT)
        }
        if (pkg != null) intent.setPackage(pkg)
        return try {
            context.startActivity(intent)
            true
        } catch (e: Exception) {
            false
        }
    }

    /** Starts turn by turn guidance in the chosen navigation app. */
    fun navigate(destination: String): Boolean = if (settings.navApp.value == "waze" && apps.installed(WAZE)) {
        start(Intent(Intent.ACTION_VIEW, Uri.parse("https://waze.com/ul?q=${Uri.encode(destination)}&navigate=yes")), WAZE)
    } else {
        start(Intent(Intent.ACTION_VIEW, Uri.parse("google.navigation:q=${Uri.encode(destination)}")), MAPS)
    }

    /** Shows places on the map of Google Maps, e.g. "petrol station" or "Italian restaurant". */
    fun searchPlaces(query: String): Boolean =
        start(Intent(Intent.ACTION_VIEW, Uri.parse("geo:0,0?q=${Uri.encode(query)}")), MAPS)

    /** Plays a song, artist or playlist. app: spotify or youtube_music, otherwise whatever is installed. */
    fun playMusic(query: String, app: String?): Boolean {
        val pkg = when (app) {
            "youtube_music" -> YT_MUSIC
            "spotify" -> SPOTIFY
            else -> listOf(SPOTIFY, YT_MUSIC).firstOrNull { apps.installed(it) }
        }
        val play = Intent(android.provider.MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH)
            .putExtra(SearchManager.QUERY, query)
            .putExtra(android.provider.MediaStore.EXTRA_MEDIA_FOCUS, "vnd.android.cursor.item/*")
        if (start(play, pkg)) return true
        return pkg == SPOTIFY && start(Intent(Intent.ACTION_VIEW, Uri.parse("spotify:search:${Uri.encode(query)}")), SPOTIFY)
    }

    /** Searches YouTube for a video. */
    fun youtube(query: String): Boolean =
        start(Intent(Intent.ACTION_SEARCH).putExtra(SearchManager.QUERY, query), YOUTUBE) ||
            start(Intent(Intent.ACTION_VIEW, Uri.parse("https://www.youtube.com/results?search_query=${Uri.encode(query)}")), YOUTUBE)

    /** Hands over to Google: a question goes to the Google app, without one Gemini starts listening. */
    fun gemini(question: String?): Boolean = if (!question.isNullOrBlank()) {
        start(Intent(Intent.ACTION_WEB_SEARCH).putExtra(SearchManager.QUERY, question), GOOGLE)
    } else {
        start(Intent(Intent.ACTION_VOICE_COMMAND), GOOGLE) || start(Intent(Intent.ACTION_ASSIST))
    }

    companion object {
        const val MAPS = "com.google.android.apps.maps"
        const val WAZE = "com.waze"
        const val SPOTIFY = "com.spotify.music"
        const val YT_MUSIC = "com.google.android.apps.youtube.music"
        const val YOUTUBE = "com.google.android.youtube"
        const val GOOGLE = "com.google.android.googlequicksearchbox"
    }
}
