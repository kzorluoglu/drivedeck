package com.koray.tboxtesla.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.android.gms.maps.model.MapStyleOptions
import com.google.maps.android.compose.GoogleMap
import com.google.maps.android.compose.MapProperties
import com.google.maps.android.compose.MapUiSettings

/**
 * Google map with the own position. Without an API key in the build there is only a note.
 * Navigation itself runs in the Google Maps or Waze app.
 */
@Composable
fun MapPanel(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    if (model.mapsKey.isBlank()) {
        Box(modifier, contentAlignment = Alignment.Center) {
            Text(lang.t("Karte: kein Google Maps API-Schlüssel im Build"), color = Palette.muted, fontSize = 14.sp, modifier = Modifier.padding(24.dp))
        }
        return
    }
    GoogleMap(
        modifier = modifier,
        properties = MapProperties(
            isMyLocationEnabled = model.locationAllowed,
            mapStyleOptions = MapStyleOptions(DARK_STYLE),
        ),
        uiSettings = MapUiSettings(
            zoomControlsEnabled = false,
            myLocationButtonEnabled = false,
            mapToolbarEnabled = false,
            compassEnabled = false,
        ),
    )
}

/** Dark grey map, close to the Esri style the web interface had. */
private const val DARK_STYLE = """[
 {"elementType":"geometry","stylers":[{"color":"#1d1e22"}]},
 {"elementType":"labels.text.fill","stylers":[{"color":"#8b8c94"}]},
 {"elementType":"labels.text.stroke","stylers":[{"color":"#111214"}]},
 {"featureType":"poi","stylers":[{"visibility":"off"}]},
 {"featureType":"road","elementType":"geometry","stylers":[{"color":"#2c2d33"}]},
 {"featureType":"road.highway","elementType":"geometry","stylers":[{"color":"#3a3b42"}]},
 {"featureType":"transit","stylers":[{"visibility":"off"}]},
 {"featureType":"water","elementType":"geometry","stylers":[{"color":"#0b0c0e"}]}
]"""
