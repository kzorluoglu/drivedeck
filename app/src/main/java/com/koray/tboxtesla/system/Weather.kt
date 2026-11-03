package com.koray.tboxtesla.system

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.URL

/** Current weather from Open-Meteo, no key needed. */
data class Weather(val temp: Double, val code: Int, val wind: Double)

object WeatherApi {
    suspend fun now(lat: Double, lng: Double): Weather = withContext(Dispatchers.IO) {
        val url = "https://api.open-meteo.com/v1/forecast?latitude=$lat&longitude=$lng&current=temperature_2m,weather_code,wind_speed_10m&timezone=auto"
        val json = JSONObject(URL(url).readText()).getJSONObject("current")
        Weather(json.getDouble("temperature_2m"), json.getInt("weather_code"), json.optDouble("wind_speed_10m"))
    }

    /** WMO code to a short German text, translated by the caller. */
    fun text(code: Int): String = when (code) {
        0 -> "Klar"
        1, 2 -> "Leicht bewölkt"
        3 -> "Bewölkt"
        45, 48 -> "Nebel"
        in 51..57 -> "Niesel"
        in 61..67, in 80..82 -> "Regen"
        in 71..77, 85, 86 -> "Schnee"
        in 95..99 -> "Gewitter"
        else -> ""
    }
}
