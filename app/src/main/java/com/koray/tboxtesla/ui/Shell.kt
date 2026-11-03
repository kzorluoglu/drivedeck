package com.koray.tboxtesla.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** The whole screen: car panel left, map right, dock below, sheets over the map. */
@Composable
fun Shell(model: AppModel) {
    val langCode by model.settings.lang.flow.collectAsState()
    val lang = Lang(langCode)
    val appsButton = remember { FocusRequester() }

    BackHandler(enabled = model.sheet != Sheet.None) { model.sheet = Sheet.None }

    CompositionLocalProvider(LocalLang provides lang) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Palette.bg)) {
            val dockHeight = maxHeight * 0.13f
            val carWidth = maxWidth * 0.34f
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().weight(1f)) {
                    CarPanel(model, Modifier.fillMaxHeight().width(carWidth))
                    Box(Modifier.weight(1f).fillMaxHeight().padding(start = 6.dp, end = 10.dp, top = 10.dp)
                        .clip(RoundedCornerShape(18.dp)).background(Palette.panel)) {
                        MapPanel(model, Modifier.fillMaxSize())
                        TopStatus(Modifier.align(Alignment.TopEnd).padding(12.dp))
                        when (model.sheet) {
                            Sheet.Apps -> AppsSheet(model)
                            Sheet.Pair -> PairSheet(model)
                            Sheet.Car -> CarSheet(model)
                            Sheet.Update -> UpdateSheet(model)
                            Sheet.None -> Unit
                        }
                        model.toast?.let { Toast(it, Modifier.align(Alignment.BottomCenter).padding(16.dp)) }
                    }
                }
                Dock(model, appsButton, Modifier.fillMaxWidth().height(dockHeight))
            }
        }
    }

    LaunchedEffect(Unit) {
        // something must have the focus, otherwise the keys of the car do nothing
        delay(300)
        runCatching { appsButton.requestFocus() }
    }
}

@Composable
private fun TopStatus(modifier: Modifier) {
    var now by remember { mutableStateOf(Date()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = Date()
            delay(5000)
        }
    }
    Row(modifier.clip(RoundedCornerShape(12.dp)).background(Palette.panel.copy(alpha = 0.85f)).padding(horizontal = 12.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(SimpleDateFormat("HH:mm", Locale.GERMANY).format(now), color = Palette.text, fontSize = 16.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun CarPanel(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    Column(modifier.padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("P", color = Palette.text, fontSize = 18.sp, fontWeight = FontWeight.Bold)
            Spacer(Modifier.width(10.dp))
            Text("D", color = Palette.muted, fontSize = 18.sp)
        }
        Spacer(Modifier.height(8.dp))
        Text("0", color = Palette.text, fontSize = 64.sp, fontWeight = FontWeight.Light)
        Text("KM/H", color = Palette.muted, fontSize = 12.sp)
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            Icon(Icons.car, contentDescription = lang.t("Fahrzeug"), tint = Palette.muted, modifier = Modifier.size(120.dp))
        }
    }
}

@Composable
private fun Dock(model: AppModel, appsButton: FocusRequester, modifier: Modifier) {
    val lang = LocalLang.current
    val dock by model.settings.dock.flow.collectAsState()
    val pinned = dock.mapNotNull { pkg -> model.installed.firstOrNull { it.pkg == pkg } }
    Row(modifier.padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        DockButton(Icons.car, lang.t("Fahrzeug")) { model.sheet = if (model.sheet == Sheet.Car) Sheet.None else Sheet.Car }
        Spacer(Modifier.weight(1f))
        for (app in pinned) {
            Column(Modifier.fillMaxHeight().pressable { model.launch(app.pkg) }.padding(horizontal = 10.dp, vertical = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Image(app.icon, contentDescription = app.label, modifier = Modifier.weight(1f).aspectSquare())
                Text(app.label, color = Palette.muted, fontSize = 10.sp, maxLines = 1)
            }
        }
        Spacer(Modifier.weight(1f))
        DockButton(Icons.apps, lang.t("Apps"), Modifier.focusRequester(appsButton)) {
            model.sheet = if (model.sheet == Sheet.Apps) Sheet.None else Sheet.Apps
        }
        DockButton(Icons.left, "", compact = true) { model.changeVolume(-1) }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.volume, null, tint = Palette.muted, modifier = Modifier.size(20.dp))
            Text("${model.volume}", color = Palette.text, fontSize = 15.sp, modifier = Modifier.padding(start = 4.dp))
        }
        DockButton(Icons.right, "", compact = true) { model.changeVolume(1) }
    }
}

private fun Modifier.aspectSquare() = this.then(Modifier.size(34.dp))

@Composable
fun DockButton(icon: ImageVector, label: String, modifier: Modifier = Modifier, compact: Boolean = false, onClick: () -> Unit) {
    Column(modifier.fillMaxHeight().pressable(onClick = onClick).padding(horizontal = if (compact) 6.dp else 12.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Icon(icon, contentDescription = label, tint = Palette.text, modifier = Modifier.size(if (compact) 22.dp else 26.dp))
        if (label.isNotEmpty()) {
            Text(label, color = Palette.muted, fontSize = 10.sp, maxLines = 1)
        }
    }
}

@Composable
private fun Toast(text: String, modifier: Modifier) {
    Text(text, color = Palette.text, fontSize = 15.sp,
        modifier = modifier.clip(RoundedCornerShape(12.dp)).background(Palette.panel2).padding(horizontal = 16.dp, vertical = 10.dp))
}

@Composable
fun Dot(on: Boolean) {
    Box(Modifier.size(8.dp).clip(CircleShape).background(if (on) Palette.ok else Palette.muted))
}
