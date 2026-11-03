package com.koray.tboxtesla.ui

import android.annotation.SuppressLint
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.location.LocationComponentActivationOptions
import org.maplibre.android.location.LocationComponentOptions
import org.maplibre.android.location.modes.CameraMode
import org.maplibre.android.location.modes.RenderMode
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style

/**
 * The map: MapLibre with the free Esri tiles, dark grey or satellite, no key needed. It follows the car, turns
 * with the heading and tilts while driving. Navigation itself runs in Google Maps or Waze.
 */
@Composable
fun MapPanel(model: AppModel, modifier: Modifier) {
    val context = LocalContext.current
    val style by model.settings.mapStyle.flow.collectAsState()
    val fix by model.gps.fix.collectAsState()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val holder = remember { MapHolder() }
    val mapView = remember { createMap(context, holder) }

    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> mapView.onStart()
                Lifecycle.Event.ON_RESUME -> mapView.onResume()
                Lifecycle.Event.ON_PAUSE -> mapView.onPause()
                Lifecycle.Event.ON_STOP -> mapView.onStop()
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
        }
    }

    LaunchedEffect(style, holder.map) {
        val map = holder.map ?: return@LaunchedEffect
        map.setStyle(Style.Builder().fromJson(styleJson(style))) { loaded ->
            holder.style = loaded
            enableLocation(context, map, loaded, model.locationAllowed)
        }
    }

    LaunchedEffect(fix, holder.map) {
        val map = holder.map ?: return@LaunchedEffect
        val f = fix ?: return@LaunchedEffect
        val moving = f.speed > 3f
        // follows the car: heading up and tilted while driving, north up when standing
        val camera = CameraPosition.Builder()
            .target(LatLng(f.lat, f.lng))
            .zoom(if (moving) 16.5 else 15.5)
            .bearing(if (moving && f.heading >= 0) f.heading.toDouble() else 0.0)
            .tilt(if (moving) 50.0 else 0.0)
            .padding(0.0, if (moving) 260.0 else 0.0, 0.0, 0.0)
            .build()
        map.animateCamera(CameraUpdateFactory.newCameraPosition(camera), 900)
    }

    Box(modifier) {
        AndroidView({ mapView }, Modifier.matchParentSize())
        // satellite or map, like the map button of the car
        Column(Modifier.align(Alignment.CenterEnd).padding(14.dp)) {
            Box(Modifier.size(46.dp).clip(RoundedCornerShape(12.dp)).background(Color(0xE61E1F23))
                .pressable(shape = RoundedCornerShape(12.dp)) {
                    model.settings.mapStyle.value = if (style == "satellite") "dark" else "satellite"
                }, contentAlignment = Alignment.Center) {
                Icon(if (style == "satellite") Icons.map else Icons.globe, null, tint = Palette.text, modifier = Modifier.size(24.dp))
            }
        }
    }
}

private class MapHolder {
    var map: MapLibreMap? by mutableStateOf(null)
    var style: Style? = null
}

private fun createMap(context: Context, holder: MapHolder): MapView {
    MapLibre.getInstance(context)
    return MapView(context).apply {
        onCreate(null)
        getMapAsync { map ->
            map.uiSettings.apply {
                isAttributionEnabled = true
                isLogoEnabled = false
                isCompassEnabled = false
                isRotateGesturesEnabled = true
            }
            map.cameraPosition = CameraPosition.Builder().target(LatLng(47.61, 7.66)).zoom(13.0).build()
            holder.map = map
        }
    }
}

@SuppressLint("MissingPermission")
private fun enableLocation(context: Context, map: MapLibreMap, style: Style, allowed: Boolean) {
    if (!allowed) return
    val component = map.locationComponent
    val options = LocationComponentOptions.builder(context)
        .foregroundTintColor(android.graphics.Color.rgb(62, 106, 225))
        .bearingTintColor(android.graphics.Color.rgb(62, 106, 225))
        .accuracyAlpha(0.15f)
        .build()
    component.activateLocationComponent(LocationComponentActivationOptions.builder(context, style).locationComponentOptions(options).build())
    component.isLocationComponentEnabled = true
    // the camera is moved by the panel itself, see the fix effect
    component.cameraMode = CameraMode.NONE
    component.renderMode = RenderMode.GPS
}

private const val ESRI = "https://server.arcgisonline.com/ArcGIS/rest/services"

/** Raster style: dark grey base with labels, or satellite images with roads and places on top. */
private fun styleJson(style: String): String {
    val layers = if (style == "satellite") {
        listOf("$ESRI/World_Imagery/MapServer/tile/{z}/{y}/{x}", "$ESRI/Reference/World_Transportation/MapServer/tile/{z}/{y}/{x}",
            "$ESRI/Reference/World_Boundaries_and_Places/MapServer/tile/{z}/{y}/{x}")
    } else {
        listOf("$ESRI/Canvas/World_Dark_Gray_Base/MapServer/tile/{z}/{y}/{x}", "$ESRI/Canvas/World_Dark_Gray_Reference/MapServer/tile/{z}/{y}/{x}")
    }
    val sources = layers.mapIndexed { i, url ->
        "\"s$i\":{\"type\":\"raster\",\"tiles\":[\"$url\"],\"tileSize\":256,\"maxzoom\":${if (style == "satellite") 19 else 16},\"attribution\":\"Esri\"}"
    }.joinToString(",")
    val rasters = layers.indices.joinToString(",") { "{\"id\":\"l$it\",\"type\":\"raster\",\"source\":\"s$it\"}" }
    return """{"version":8,"sources":{$sources},"layers":[{"id":"bg","type":"background","paint":{"background-color":"#1d1e22"}},$rasters]}"""
}
