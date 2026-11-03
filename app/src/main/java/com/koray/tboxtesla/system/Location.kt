package com.koray.tboxtesla.system

import android.annotation.SuppressLint
import android.content.Context
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Looper
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Position, speed and heading from the GPS of the box. */
data class Fix(
    val lat: Double,
    val lng: Double,
    /** km/h, smoothed, under 0.5 counts as standing */
    val speed: Float,
    /** degrees, -1 when unknown */
    val heading: Float,
    val altitude: Double,
    val accuracy: Float,
    val time: Long,
)

/**
 * Follows the GPS. Speed comes from the Doppler value of the fix when there is one, otherwise from the distance
 * between two fixes, and is smoothed like in the web interface.
 */
class Gps(context: Context) {
    private val manager = context.getSystemService(Context.LOCATION_SERVICE) as LocationManager
    private val state = MutableStateFlow<Fix?>(null)
    val fix: StateFlow<Fix?> = state
    private var last: Location? = null
    private var smooth = 0f
    private var started = false

    private val listener = LocationListener { location -> update(location) }

    @SuppressLint("MissingPermission")
    fun start() {
        if (started) return
        try {
            for (provider in listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)) {
                if (manager.allProviders.contains(provider)) {
                    manager.requestLocationUpdates(provider, 1000L, 0f, listener, Looper.getMainLooper())
                }
            }
            manager.getLastKnownLocation(LocationManager.GPS_PROVIDER)?.let { update(it) }
            started = true
        } catch (e: SecurityException) {
            // asked again when the permission comes
        }
    }

    private fun update(location: Location) {
        // a network fix does not replace a fresh GPS fix
        val previous = last
        if (location.provider == LocationManager.NETWORK_PROVIDER && previous != null &&
            previous.provider == LocationManager.GPS_PROVIDER && location.time - previous.time < 10_000) {
            return
        }
        var kmh = if (location.hasSpeed()) location.speed * 3.6f else {
            if (previous != null && location.time > previous.time) {
                location.distanceTo(previous) / ((location.time - previous.time) / 1000f) * 3.6f
            } else 0f
        }
        if (location.hasAccuracy() && location.accuracy > 50 && !location.hasSpeed()) {
            kmh = smooth
        }
        smooth = smooth * 0.5f + kmh * 0.5f
        if (smooth < 0.5f) smooth = 0f
        last = location
        state.value = Fix(
            location.latitude, location.longitude, smooth,
            if (location.hasBearing() && smooth > 3) location.bearing else state.value?.heading ?: -1f,
            location.altitude, location.accuracy, location.time,
        )
    }
}
