package com.koray.tboxtesla.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.koray.tboxtesla.system.WeatherApi
import kotlinx.coroutines.delay
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

/**
 * The whole screen: the car on its road left, the map right, the bar along the bottom. The app tray rises from
 * the bar, the controls cover the map.
 */
@Composable
fun Shell(model: AppModel) {
    val langCode by model.settings.lang.flow.collectAsState()
    val lang = Lang(langCode)
    val home = remember { FocusRequester() }

    BackHandler(enabled = model.sheet != Sheet.None) { model.sheet = Sheet.None }
    BackHandler(enabled = model.sheet == Sheet.None && (model.assistant.mood != com.koray.tboxtesla.assistant.Mood.Idle || model.assistant.answer.isNotEmpty())) {
        model.assistant.close()
    }

    CompositionLocalProvider(LocalLang provides lang) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Palette.bg)) {
            val barHeight = maxHeight * 0.115f
            val carWidth = maxWidth * 0.36f
            val trayHeight = maxHeight * 0.52f
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().weight(1f)) {
                    CarPanel(model, Modifier.fillMaxHeight().width(carWidth))
                    Box(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(topStart = 18.dp, bottomStart = 18.dp))
                        .background(Palette.panel)) {
                        MapPanel(model, Modifier.fillMaxSize())
                        NavigateBox(model, Modifier.align(Alignment.TopStart).padding(14.dp))
                        StatusBar(model, Modifier.align(Alignment.TopEnd).padding(14.dp))
                        MediaCard(model, Modifier.align(Alignment.BottomStart).padding(14.dp))
                        AssistantBanner(model.assistant, Modifier.align(Alignment.TopCenter).padding(top = 72.dp))
                        if (model.sheet == Sheet.Controls) ControlsPanel(model)
                        if (model.sheet == Sheet.Update) UpdateSheet(model)
                        model.toast?.let { Toast(it, Modifier.align(Alignment.BottomCenter).padding(16.dp)) }
                    }
                }
                BottomBar(model, home, Modifier.fillMaxWidth().height(barHeight))
            }
            AnimatedVisibility(
                visible = model.sheet == Sheet.Apps,
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = barHeight),
                enter = slideInVertically { it } + fadeIn(),
                exit = slideOutVertically { it } + fadeOut(),
            ) {
                AppTray(model, Modifier.fillMaxWidth().height(trayHeight))
            }
        }
    }

    LaunchedEffect(Unit) {
        // something must have the focus, otherwise the keys of the car do nothing
        delay(400)
        runCatching { home.requestFocus() }
    }
}

/** P R N D, the speed and the car on its road. */
@Composable
private fun CarPanel(model: AppModel, modifier: Modifier) {
    val fix by model.gps.fix.collectAsState()
    val carType by model.settings.carType.flow.collectAsState()
    val paint by model.settings.paint.flow.collectAsState()
    val speed = fix?.speed ?: 0f
    val obdSpeed = model.obd?.optDouble("speed", Double.NaN)?.takeIf { !it.isNaN() }?.toFloat()
    val shown = obdSpeed ?: speed
    Box(modifier) {
        CarView(carType, paint, shown, Modifier.fillMaxSize())
        Row(Modifier.fillMaxWidth().padding(horizontal = 22.dp, vertical = 14.dp), verticalAlignment = Alignment.Top) {
            Gears(if (shown > 2f) "D" else "P")
            Spacer(Modifier.weight(1f))
            model.obd?.optDouble("fuel", Double.NaN)?.takeIf { !it.isNaN() }?.let {
                Text("${it.roundToInt()} %", color = Palette.text, fontSize = 15.sp)
            }
        }
        Column(Modifier.align(Alignment.TopCenter).padding(top = 26.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Text("${shown.roundToInt()}", color = Palette.text, fontSize = 66.sp, fontWeight = FontWeight.Light, lineHeight = 66.sp)
            Text("KM/H", color = Palette.muted, fontSize = 12.sp, letterSpacing = 1.5.sp)
        }
    }
}

@Composable
private fun Gears(active: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        for (g in listOf("P", "R", "N", "D")) {
            Text(g, color = if (g == active) Palette.text else Palette.muted.copy(alpha = 0.6f),
                fontSize = 17.sp, fontWeight = if (g == active) FontWeight.Bold else FontWeight.Normal)
        }
    }
}

/** The search field on the map. Without a touch screen it asks the assistant where to go. */
@Composable
private fun NavigateBox(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    Row(
        modifier.width(300.dp).clip(RoundedCornerShape(12.dp)).background(Color(0xF01E1F23))
            .pressable(shape = RoundedCornerShape(12.dp)) { model.box.emit(com.koray.tboxtesla.BoxEvent.TalkKey) }
            .padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.search, null, tint = Palette.muted, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(10.dp))
        Text(lang.t("Navigieren"), color = Palette.muted, fontSize = 16.sp)
    }
}

@Composable
private fun StatusBar(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    var now by remember { mutableStateOf(Date()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = Date()
            delay(5000)
        }
    }
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        model.weather?.let { w ->
            Text("${lang.decimal(w.temp, 0)}°C  ${lang.t(WeatherApi.text(w.code))}", color = Palette.text, fontSize = 15.sp,
                modifier = Modifier.chip())
        }
        Text(SimpleDateFormat("HH:mm", Locale.GERMANY).format(now), color = Palette.text, fontSize = 16.sp, fontWeight = FontWeight.Medium,
            modifier = Modifier.chip())
    }
}

private fun Modifier.chip() = this.clip(RoundedCornerShape(8.dp)).background(Color(0x99000000)).padding(horizontal = 8.dp, vertical = 3.dp)

/** What plays in Spotify, YouTube Music and the others, with its controls. */
@Composable
private fun MediaCard(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    val now by model.media.now.collectAsState()
    var tick by remember { mutableStateOf(0L) }
    LaunchedEffect(now?.playing) {
        while (now?.playing == true) {
            tick = android.os.SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    Row(
        modifier.width(400.dp).clip(RoundedCornerShape(16.dp)).background(Color(0xF0141518)).padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(74.dp).clip(RoundedCornerShape(10.dp)).background(Palette.panel2), contentAlignment = Alignment.Center) {
            val art = now?.art
            if (art != null) Image(art, null, Modifier.fillMaxSize()) else Icon(Icons.music, null, tint = Palette.muted, modifier = Modifier.size(30.dp))
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(now?.title?.ifBlank { null } ?: lang.t("Keine Wiedergabe"), color = Palette.text, fontSize = 15.sp,
                fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(now?.artist ?: if (model.media.allowed) "" else lang.t("Medienzugriff fehlt"), color = Palette.muted,
                fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(6.dp))
            val n = now
            val progress = if (n == null || n.duration <= 0) 0f else {
                val pos = if (n.playing) n.position + (maxOf(tick, n.positionAt) - n.positionAt) else n.position
                (pos.toFloat() / n.duration).coerceIn(0f, 1f)
            }
            Progress(progress)
            Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                RoundButton(Icons.previous) { model.media.previous() }
                RoundButton(if (now?.playing == true) Icons.pause else Icons.play) { model.media.playPause() }
                RoundButton(Icons.next) { model.media.next() }
            }
        }
    }
}

@Composable
private fun Progress(value: Float) {
    Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(Palette.panel2)) {
        Box(Modifier.fillMaxWidth(value).fillMaxHeight().background(Palette.text))
    }
}

@Composable
fun RoundButton(icon: ImageVector, size: Int = 34, onClick: () -> Unit) {
    Box(Modifier.size(size.dp).pressable(shape = CircleShape, onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = Palette.text, modifier = Modifier.size((size * 0.6f).dp))
    }
}

/** The bar along the bottom: car, temperature, apps, volume. */
@Composable
private fun BottomBar(model: AppModel, home: FocusRequester, modifier: Modifier) {
    val lang = LocalLang.current
    val dock by model.settings.dock.flow.collectAsState()
    val pinned = dock.mapNotNull { pkg -> model.installed.firstOrNull { it.pkg == pkg } }
    Row(modifier.background(Palette.bg).padding(horizontal = 14.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
        BarIcon(Icons.car, Modifier.focusRequester(home)) {
            if (model.sheet == Sheet.Controls) model.sheet = Sheet.None else model.openControls()
        }
        Spacer(Modifier.width(18.dp))
        model.weather?.let { Text("${lang.decimal(it.temp, 0)}°", color = Palette.text, fontSize = 20.sp) }
        Spacer(Modifier.weight(1f))
        Row(Modifier.fillMaxHeight(), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
            for (app in pinned) {
                Box(Modifier.fillMaxHeight().pressable { model.launch(app.pkg) }.padding(6.dp), contentAlignment = Alignment.Center) {
                    Image(app.icon, contentDescription = app.label, modifier = Modifier.size(38.dp))
                }
            }
            BarIcon(Icons.dots) { model.sheet = if (model.sheet == Sheet.Apps) Sheet.None else Sheet.Apps }
            BarIcon(Icons.mic, tint = moodColor(model.assistant.mood)) { model.assistant.key() }
        }
        Spacer(Modifier.weight(1f))
        BarIcon(Icons.left, small = true) { model.changeVolume(-1) }
        Icon(if (model.volume == 0) Icons.mute else Icons.volume, null, tint = Palette.text, modifier = Modifier.size(26.dp))
        BarIcon(Icons.right, small = true) { model.changeVolume(1) }
    }
}

@Composable
fun BarIcon(icon: ImageVector, modifier: Modifier = Modifier, small: Boolean = false, tint: Color = Palette.text, onClick: () -> Unit) {
    Box(modifier.fillMaxHeight().pressable(onClick = onClick).padding(horizontal = if (small) 8.dp else 12.dp), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = tint, modifier = Modifier.size(if (small) 22.dp else 30.dp))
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

fun moodColor(mood: com.koray.tboxtesla.assistant.Mood): Color = when (mood) {
    com.koray.tboxtesla.assistant.Mood.Listen -> Color(0xFF3FB950)
    com.koray.tboxtesla.assistant.Mood.Think -> Palette.accent
    com.koray.tboxtesla.assistant.Mood.Speak -> Color(0xFF8E6BFF)
    com.koray.tboxtesla.assistant.Mood.Error -> Palette.danger
    else -> Palette.text
}

/** What the driver said and what the assistant answers, over the map. */
@Composable
private fun AssistantBanner(assistant: com.koray.tboxtesla.assistant.Assistant, modifier: Modifier) {
    val lang = LocalLang.current
    val mood = assistant.mood
    if (mood == com.koray.tboxtesla.assistant.Mood.Idle && assistant.answer.isEmpty()) return
    val status = when (mood) {
        com.koray.tboxtesla.assistant.Mood.Listen -> lang.t("Ich höre zu ...")
        com.koray.tboxtesla.assistant.Mood.Think -> lang.t("Einen Moment ...")
        else -> null
    }
    Row(modifier.width(560.dp).clip(RoundedCornerShape(16.dp)).background(Color(0xF0141518)).padding(14.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(14.dp).clip(CircleShape).background(moodColor(mood)))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            if (assistant.heard.isNotEmpty()) {
                Text("„${assistant.heard}“", color = Palette.muted, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Text(status ?: assistant.answer, color = Palette.text, fontSize = 16.sp, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
    }
}
