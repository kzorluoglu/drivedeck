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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.koray.tboxtesla.BoxEvent
import com.koray.tboxtesla.assistant.Actions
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
            val carWidth = maxWidth * 0.34f
            val trayHeight = maxHeight * 0.52f
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().weight(1f)) {
                    CarPanel(model, Modifier.fillMaxHeight().width(carWidth))
                    Box(Modifier.weight(1f).fillMaxHeight().padding(top = 6.dp, end = 6.dp)
                        .clip(RoundedCornerShape(16.dp)).background(Palette.panel)) {
                        MapPanel(model, Modifier.fillMaxSize())
                        NavigateBox(model, Modifier.align(Alignment.TopStart).padding(14.dp))
                        StatusBar(model, Modifier.align(Alignment.TopEnd).padding(horizontal = 18.dp, vertical = 12.dp))
                        AssistantBanner(model.assistant, Modifier.align(Alignment.TopCenter).padding(top = 72.dp))
                        if (model.sheet == Sheet.Controls) ControlsPanel(model)
                        if (model.sheet == Sheet.Update) UpdateSheet(model)
                        androidx.compose.animation.AnimatedVisibility(
                            visible = model.sheet == Sheet.Music,
                            modifier = Modifier.align(Alignment.BottomCenter),
                            enter = slideInVertically { it } + fadeIn(),
                            exit = slideOutVertically { it } + fadeOut(),
                        ) {
                            MusicSheet(model, Modifier.fillMaxSize().padding(10.dp))
                        }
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

/**
 * The left column: the gear in big letters (the speed while driving), P R N D with the fuel bar, the car on its
 * road and the media card underneath.
 */
@Composable
private fun CarPanel(model: AppModel, modifier: Modifier) {
    val fix by model.gps.fix.collectAsState()
    val carType by model.settings.carType.flow.collectAsState()
    val paint by model.settings.paint.flow.collectAsState()
    val speed = fix?.speed ?: 0f
    val obdSpeed = model.obd?.optDouble("speed", Double.NaN)?.takeIf { !it.isNaN() }?.toFloat()
    val shown = obdSpeed ?: speed
    val driving = shown > 2f
    val fuel = model.obd?.optDouble("fuel", Double.NaN)?.takeIf { !it.isNaN() }
    Column(modifier.padding(horizontal = 18.dp)) {
        Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(if (driving) "${shown.roundToInt()}" else "P", color = Palette.text, fontSize = 58.sp,
                    fontWeight = FontWeight.Normal, lineHeight = 60.sp)
                if (driving) Text("KM/H", color = Palette.muted, fontSize = 11.sp, letterSpacing = 1.5.sp)
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Gears(if (driving) "D" else "P")
            Spacer(Modifier.weight(1f))
            if (fuel != null) {
                Text("${fuel.roundToInt()} %", color = Palette.muted, fontSize = 12.sp)
                Spacer(Modifier.width(8.dp))
                Box(Modifier.width(34.dp).height(10.dp).clip(RoundedCornerShape(2.dp)).background(Palette.panel2)) {
                    Box(Modifier.fillMaxWidth((fuel / 100.0).toFloat().coerceIn(0f, 1f)).fillMaxHeight().background(Palette.ok))
                }
            }
        }
        Box(Modifier.fillMaxWidth().padding(top = 8.dp).height(2.dp).background(Palette.panel2)) {
            Box(Modifier.align(Alignment.Center).width(26.dp).fillMaxHeight().background(Palette.ok))
        }
        CarView(carType, paint, shown, Modifier.fillMaxWidth().weight(1f))
        MediaCard(model, Modifier.fillMaxWidth().padding(bottom = 10.dp))
    }
}

@Composable
private fun Gears(active: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        for (g in listOf("P", "R", "N", "D")) {
            Text(g, color = if (g == active) Palette.text else Palette.muted.copy(alpha = 0.6f),
                fontSize = 12.sp, fontWeight = if (g == active) FontWeight.Bold else FontWeight.Normal)
        }
    }
}

/** Opens the configured navigation app or asks the assistant for a destination. */
@Composable
private fun NavigateBox(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    val navApp by model.settings.navApp.flow.collectAsState()
    val preferred = if (navApp == "waze") Actions.WAZE else Actions.MAPS
    val fallback = if (preferred == Actions.WAZE) Actions.MAPS else Actions.WAZE
    val pkg = if (model.installed.any { it.pkg == preferred }) preferred
        else if (model.installed.any { it.pkg == fallback }) fallback else preferred
    val shape = RoundedCornerShape(10.dp)
    Row(
        modifier,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(Modifier.clip(shape).background(Color(0xF0161616)).pressable(shape = shape) { model.launch(pkg) }
            .padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.navigation, null, tint = Palette.text, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(10.dp))
            Text(if (pkg == Actions.WAZE) "Waze" else "Google Maps", color = Palette.text, fontSize = 14.sp)
        }
        Box(Modifier.clip(shape).background(Color(0xF0161616)).pressable(shape = shape) { model.box.emit(BoxEvent.TalkKey) }
            .padding(12.dp), contentAlignment = Alignment.Center) {
            Icon(Icons.mic, lang.t("Navigieren"), tint = Palette.text, modifier = Modifier.size(16.dp))
        }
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
    val shadow = androidx.compose.ui.text.TextStyle(shadow = androidx.compose.ui.graphics.Shadow(Color.Black, blurRadius = 6f))
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(18.dp), verticalAlignment = Alignment.CenterVertically) {
        model.weather?.let { w ->
            Text("${lang.decimal(w.temp, 0)} °C", color = Palette.text, fontSize = 13.sp, style = shadow)
        }
        Text(SimpleDateFormat("HH:mm", Locale.GERMANY).format(now), color = Palette.text, fontSize = 13.sp,
            fontWeight = FontWeight.Medium, style = shadow)
    }
}

/** Where the current song stands, 0 to 1, moving on while it plays. */
@Composable
private fun rememberProgress(now: com.koray.tboxtesla.system.NowPlaying?): Float {
    var tick by remember { mutableStateOf(0L) }
    LaunchedEffect(now?.playing) {
        while (now?.playing == true) {
            tick = android.os.SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    if (now == null || now.duration <= 0) return 0f
    val pos = if (now.playing) now.position + (maxOf(tick, now.positionAt) - now.positionAt) else now.position
    return (pos.toFloat() / now.duration).coerceIn(0f, 1f)
}

/** What plays in Spotify, YouTube Music and the others, under the car. The arrow opens the music panel. */
@Composable
private fun MediaCard(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    val now by model.media.now.collectAsState()
    val allowed by model.media.allowed.collectAsState()
    val progress = rememberProgress(now)
    Column(modifier.clip(RoundedCornerShape(12.dp)).background(Color(0xFF161616)).padding(horizontal = 10.dp, vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(40.dp).clip(RoundedCornerShape(6.dp)).background(Palette.panel2), contentAlignment = Alignment.Center) {
                val art = now?.art
                if (art != null) Image(art, null, Modifier.fillMaxSize()) else Icon(Icons.music, null, tint = Palette.muted, modifier = Modifier.size(18.dp))
            }
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(now?.title?.ifBlank { null } ?: lang.t("Keine Wiedergabe"), color = Palette.text, fontSize = 13.sp,
                    fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (allowed) {
                    Text(now?.artist.orEmpty(), color = Palette.muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else {
                    NotificationAccessButton(model)
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        Progress(progress)
        Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            if (now != null) {
                RoundButton(Icons.previous, 32) { model.media.previous() }
                RoundButton(if (now?.playing == true) Icons.pause else Icons.play, 32) { model.media.playPause() }
                RoundButton(Icons.next, 32) { model.media.next() }
            }
            RoundButton(Icons.search, 32) { model.assistant.key() }
            RoundButton(Icons.expand, 32) { model.sheet = if (model.sheet == Sheet.Music) Sheet.None else Sheet.Music }
        }
    }
}

/** The big music panel over the map: cover, song, controls, and the music apps to switch to. */
@Composable
private fun MusicSheet(model: AppModel, modifier: Modifier) {
    val lang = LocalLang.current
    val now by model.media.now.collectAsState()
    val allowed by model.media.allowed.collectAsState()
    val progress = rememberProgress(now)
    val sources = MEDIA_APPS.mapNotNull { pkg -> model.installed.firstOrNull { it.pkg == pkg } }
    Row(modifier.clip(RoundedCornerShape(16.dp)).background(Color(0xF5161616)).padding(22.dp)) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(lang.t("Musik"), color = Palette.text, fontSize = 20.sp, fontWeight = FontWeight.Medium)
                Spacer(Modifier.width(10.dp))
                Text(now?.let { n -> model.installed.firstOrNull { it.pkg == n.pkg }?.label } ?: "", color = Palette.muted, fontSize = 12.sp)
            }
            Spacer(Modifier.height(14.dp))
            Box(Modifier.size(170.dp).clip(RoundedCornerShape(8.dp)).background(Palette.panel2), contentAlignment = Alignment.Center) {
                val art = now?.art
                if (art != null) Image(art, null, Modifier.fillMaxSize()) else Icon(Icons.music, null, tint = Palette.muted, modifier = Modifier.size(56.dp))
            }
            Spacer(Modifier.height(12.dp))
            Text(now?.title?.ifBlank { null } ?: lang.t("Keine Wiedergabe"), color = Palette.text, fontSize = 17.sp,
                fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(now?.artist ?: "", color = Palette.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(10.dp))
            Box(Modifier.width(300.dp)) { Progress(progress) }
            if (!allowed) {
                NotificationAccessButton(model, Modifier.padding(top = 8.dp))
            } else if (now != null) {
                Row(Modifier.width(300.dp).padding(top = 8.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
                    RoundButton(Icons.previous, 40) { model.media.previous() }
                    RoundButton(if (now?.playing == true) Icons.pause else Icons.play, 44) { model.media.playPause() }
                    RoundButton(Icons.next, 40) { model.media.next() }
                }
            }
        }
        Column(Modifier.width(320.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(lang.t("Quellen"), color = Palette.text, fontSize = 15.sp, modifier = Modifier.weight(1f))
                RoundButton(Icons.close, 34) { model.sheet = Sheet.None }
            }
            Spacer(Modifier.height(8.dp))
            for (app in sources) {
                val playing = now?.pkg == app.pkg
                Row(
                    Modifier.fillMaxWidth().padding(vertical = 3.dp).clip(RoundedCornerShape(10.dp))
                        .background(if (playing) Color(0xFF242424) else Color.Transparent)
                        .pressable(shape = RoundedCornerShape(10.dp)) { model.launch(app.pkg) }
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Image(app.icon, null, Modifier.size(32.dp).clip(RoundedCornerShape(6.dp)))
                    Spacer(Modifier.width(12.dp))
                    Text(app.label, color = Palette.text, fontSize = 14.sp, modifier = Modifier.weight(1f))
                    if (playing) Icon(Icons.music, null, tint = Palette.muted, modifier = Modifier.size(16.dp))
                }
            }
        }
    }
}

@Composable
private fun NotificationAccessButton(model: AppModel, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val lang = LocalLang.current
    val shape = RoundedCornerShape(6.dp)
    Text(lang.t("Benachrichtigungszugriff öffnen"), color = Palette.text, fontSize = 12.sp,
        modifier = modifier.clip(shape).background(Palette.panel2).pressable(shape = shape) {
            if (!model.media.openAccessSettings(context)) {
                model.show(lang.t("Benachrichtigungseinstellungen nicht verfügbar"))
            }
        }.padding(horizontal = 8.dp, vertical = 6.dp))
}

/** Music apps offered in the music panel, in this order, when they are installed. */
private val MEDIA_APPS = listOf(
    "com.spotify.music", "com.google.android.apps.youtube.music", "com.google.android.youtube",
    "com.netflix.mediaclient", "org.videolan.vlc", "de.radio.android", "com.audible.application",
)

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

/** The black bar along the bottom: car and outside temperature, the pinned apps, music, apps, assistant, volume. */
@Composable
private fun BottomBar(model: AppModel, home: FocusRequester, modifier: Modifier) {
    val lang = LocalLang.current
    val dock by model.settings.dock.flow.collectAsState()
    val pinned = dock.mapNotNull { pkg -> model.installed.firstOrNull { it.pkg == pkg } }
    Row(modifier.background(Color.Black).padding(horizontal = 18.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        BarIcon(Icons.car, Modifier.focusRequester(home)) {
            if (model.sheet == Sheet.Controls) model.sheet = Sheet.None else model.openControls()
        }
        Spacer(Modifier.width(28.dp))
        model.weather?.let { Text("${lang.decimal(it.temp, 0)}°", color = Palette.text, fontSize = 24.sp, fontWeight = FontWeight.Light) }
        Spacer(Modifier.weight(1f))
        Row(Modifier.fillMaxHeight(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            for (app in pinned) {
                Box(Modifier.fillMaxHeight().pressable { model.launch(app.pkg) }.padding(8.dp), contentAlignment = Alignment.Center) {
                    Image(app.icon, contentDescription = app.label, modifier = Modifier.size(34.dp))
                }
            }
            BarIcon(Icons.music, tint = if (model.sheet == Sheet.Music) Palette.text else Palette.text.copy(alpha = 0.85f)) {
                model.sheet = if (model.sheet == Sheet.Music) Sheet.None else Sheet.Music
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
        Icon(icon, null, tint = tint, modifier = Modifier.size(if (small) 20.dp else 26.dp))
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
