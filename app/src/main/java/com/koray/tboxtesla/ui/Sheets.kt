package com.koray.tboxtesla.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Takes the focus once it is shown. */
@Composable
private fun FocusOnShow(requester: FocusRequester, key: Any = Unit) {
    LaunchedEffect(key) {
        delay(120)
        runCatching { requester.requestFocus() }
    }
}

@Composable
fun Tile(title: String, subtitle: String, modifier: Modifier = Modifier, on: Boolean = false, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(12.dp)).background(if (on) Palette.accent else Palette.panel2)
        .pressable(shape = RoundedCornerShape(12.dp), onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(title, color = Palette.text, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (subtitle.isNotEmpty()) {
            Text(subtitle, color = if (on) Palette.text.copy(alpha = 0.85f) else Palette.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A row of choices, the chosen one filled, like the segmented buttons of the car's settings. */
@Composable
fun Segments(options: List<Pair<String, String>>, chosen: String, modifier: Modifier = Modifier, onChoose: (String) -> Unit) {
    Row(modifier.clip(RoundedCornerShape(10.dp)).background(Palette.panel2).padding(3.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        for ((id, label) in options) {
            Box(Modifier.weight(1f).clip(RoundedCornerShape(8.dp)).background(if (id == chosen) Color(0xFF3A3B41) else Color.Transparent)
                .pressable(shape = RoundedCornerShape(8.dp)) { onChoose(id) }.padding(vertical = 9.dp), contentAlignment = Alignment.Center) {
                Text(label, color = if (id == chosen) Palette.text else Palette.muted, fontSize = 14.sp, maxLines = 1)
            }
        }
    }
}

@Composable
private fun Section(text: String) {
    Text(text, color = Palette.text, fontSize = 17.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(top = 14.dp, bottom = 8.dp))
}

@Composable
private fun SettingRow(title: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Row(modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, color = Palette.text, fontSize = 15.sp, modifier = Modifier.width(190.dp))
        Box(Modifier.weight(1f)) { content() }
    }
}

/** All apps of the box. Enter starts one next to DriveDeck, holding Enter pins it to the bar. */
@Composable
fun AppTray(model: AppModel, modifier: Modifier) {
    val dock by model.settings.dock.flow.collectAsState()
    val first = remember { FocusRequester() }
    Column(modifier.padding(horizontal = 10.dp).clip(RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp))
        .background(Color(0xF5191A1D)).padding(horizontal = 22.dp, vertical = 14.dp)) {
        Box(Modifier.align(Alignment.CenterHorizontally).width(46.dp).height(4.dp).clip(RoundedCornerShape(2.dp)).background(Palette.muted.copy(alpha = 0.5f)))
        Spacer(Modifier.height(10.dp))
        LazyVerticalGrid(GridCells.Adaptive(104.dp), Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            itemsIndexed(model.installed, key = { _, app -> app.pkg }) { index, app ->
                Column(
                    Modifier.then(if (index == 0) Modifier.focusRequester(first) else Modifier)
                        .pressable(onLongClick = { model.togglePin(app.pkg) }) {
                            model.sheet = Sheet.None
                            model.launch(app.pkg)
                        }.padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box {
                        Image(app.icon, contentDescription = null, modifier = Modifier.size(48.dp))
                        if (app.pkg in dock) {
                            Box(Modifier.align(Alignment.TopEnd).size(10.dp).clip(RoundedCornerShape(5.dp)).background(Palette.accent))
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(app.label, color = Palette.text, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                }
            }
        }
    }
    FocusOnShow(first)
}

private data class MenuEntry(val page: ControlsPage, val icon: ImageVector, val label: String)

/** The controls over the map: a menu on the left, the page on the right. */
@Composable
fun ControlsPanel(model: AppModel) {
    val lang = LocalLang.current
    val entries = listOf(
        MenuEntry(ControlsPage.Quick, Icons.car, lang.t("Schnellsteuerung")),
        MenuEntry(ControlsPage.Car, Icons.car, lang.t("Fahrzeug")),
        MenuEntry(ControlsPage.Display, Icons.display, lang.t("Anzeige")),
        MenuEntry(ControlsPage.Navigation, Icons.navigation, lang.t("Navigation")),
        MenuEntry(ControlsPage.Pair, Icons.phone, lang.t("Koppeln")),
        MenuEntry(ControlsPage.Software, Icons.download, lang.t("Software")),
        MenuEntry(ControlsPage.System, Icons.gear, lang.t("System")),
    )
    val first = remember { FocusRequester() }
    Row(Modifier.fillMaxSize().background(Color(0xFA111214))) {
        Column(Modifier.width(220.dp).fillMaxHeight().background(Color(0xFF0B0B0C)).padding(vertical = 12.dp, horizontal = 8.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp)) {
            for (entry in entries) {
                val active = entry.page == model.controlsPage
                Row(
                    Modifier.fillMaxWidth().then(if (active) Modifier.focusRequester(first) else Modifier)
                        .clip(RoundedCornerShape(10.dp)).background(if (active) Palette.panel2 else Color.Transparent)
                        .pressable(shape = RoundedCornerShape(10.dp)) { model.controlsPage = entry.page }
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(entry.icon, null, tint = if (active) Palette.text else Palette.muted, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(12.dp))
                    Text(entry.label, color = if (active) Palette.text else Palette.muted, fontSize = 15.sp)
                }
            }
        }
        Column(Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()).padding(horizontal = 26.dp, vertical = 10.dp)) {
            when (model.controlsPage) {
                ControlsPage.Quick -> QuickPage(model)
                ControlsPage.Car -> CarPage(model)
                ControlsPage.Display -> DisplayPage(model)
                ControlsPage.Navigation -> NavigationPage(model)
                ControlsPage.Pair -> PairPage(model)
                ControlsPage.Software -> SoftwarePage(model)
                ControlsPage.System -> SystemPage(model)
            }
        }
    }
    FocusOnShow(first)
}

@Composable
private fun QuickPage(model: AppModel) {
    val lang = LocalLang.current
    val driveLock by model.settings.driveLock.flow.collectAsState()
    val split by model.settings.split.flow.collectAsState()
    Section(lang.t("Schnellsteuerung"))
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Tile(lang.t("Fahrsperre"), lang.t(if (driveLock) "An" else "Aus"), Modifier.weight(1f), on = driveLock) { model.settings.driveLock.value = !driveLock }
        Tile(lang.t("Apps daneben"), lang.t(if (split) "An" else "Aus"), Modifier.weight(1f), on = split) { model.settings.split.value = !split }
        Tile(lang.t("Assistent"), lang.t("Sprechen")) { model.box.emit(com.koray.tboxtesla.BoxEvent.TalkKey) }
    }
    Section(lang.t("Fahrdaten"))
    val fix by model.gps.fix.collectAsState()
    val obd = model.obd
    Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
        Value(lang.t("Höhe"), fix?.let { "${it.altitude.toInt()} m" } ?: "--")
        Value(lang.t("Kurs"), fix?.heading?.takeIf { it >= 0 }?.let { "${it.toInt()}°" } ?: "--")
        Value(lang.t("Genauigkeit"), fix?.let { "${it.accuracy.toInt()} m" } ?: "--")
        if (obd != null) {
            Value(lang.t("Drehzahl"), obd.optString("rpm", "--"))
            Value(lang.t("Kühlmittel"), obd.optString("coolant", "--") + " °C")
        }
    }
}

@Composable
private fun Value(label: String, value: String) {
    Column {
        Text(value, color = Palette.text, fontSize = 22.sp, fontWeight = FontWeight.Light)
        Text(label, color = Palette.muted, fontSize = 12.sp)
    }
}

@Composable
private fun CarPage(model: AppModel) {
    val lang = LocalLang.current
    val carType by model.settings.carType.flow.collectAsState()
    val paint by model.settings.paint.flow.collectAsState()
    Section(lang.t("Fahrzeugtyp"))
    for (row in CAR_TYPES.chunked(4)) {
        Row(Modifier.padding(bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((id, name) in row) {
                Tile(lang.t(name), "", Modifier.weight(1f), on = id == carType) { model.settings.carType.value = id }
            }
            repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
    Section(lang.t("Lackfarbe"))
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        for ((id, name) in PAINTS) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(44.dp).clip(RoundedCornerShape(22.dp))
                    .background(Color(0xFF000000 or (PAINT_RGB[id] ?: 0).toLong()))
                    .pressable(shape = RoundedCornerShape(22.dp), ring = if (id == paint) 4.dp else 3.dp) { model.settings.paint.value = id })
                Text(lang.t(name), color = if (id == paint) Palette.text else Palette.muted, fontSize = 12.sp, modifier = Modifier.padding(top = 4.dp))
            }
        }
    }
}

@Composable
private fun DisplayPage(model: AppModel) {
    val lang = LocalLang.current
    val code by model.settings.lang.flow.collectAsState()
    Section(lang.t("Anzeige"))
    SettingRow(lang.t("Sprache")) {
        Segments(Lang.ALL.map { it to Lang(it).name }, code) { model.settings.lang.value = it }
    }
}

@Composable
private fun NavigationPage(model: AppModel) {
    val lang = LocalLang.current
    val navApp by model.settings.navApp.flow.collectAsState()
    val split by model.settings.split.flow.collectAsState()
    Section(lang.t("Navigation"))
    SettingRow(lang.t("Navi-App")) {
        Segments(listOf("maps" to "Google Maps", "waze" to "Waze"), navApp) { model.settings.navApp.value = it }
    }
    SettingRow(lang.t("Apps öffnen")) {
        Segments(listOf("split" to lang.t("Daneben"), "full" to lang.t("Vollbild")), if (split) "split" else "full") {
            model.settings.split.value = it == "split"
        }
    }
}

/** QR code for the phone page, the phone sends the OpenRouter key, logins and destinations. */
@Composable
private fun PairPage(model: AppModel) {
    val lang = LocalLang.current
    var url by remember { mutableStateOf<String?>(null) }
    var qr by remember { mutableStateOf<ImageBitmap?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        try {
            val link = withContext(Dispatchers.IO) { model.box.pairingUrl() }
            url = link
            qr = withContext(Dispatchers.Default) { qrCode(link, 480) }
        } catch (e: Exception) {
            error = e.message
        }
    }
    Section(lang.t("Koppeln"))
    Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
        Box(Modifier.size(210.dp).clip(RoundedCornerShape(12.dp)).background(Color.White).padding(10.dp)) {
            qr?.let { Image(it, contentDescription = url, modifier = Modifier.fillMaxSize()) }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(lang.t("Mit dem Handy scannen, dann Schlüssel und Anmeldungen dort eintragen."), color = Palette.text, fontSize = 15.sp)
            Text(url ?: error ?: "...", color = Palette.muted, fontSize = 12.sp)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Dot(model.box.hasKey)
                Text(if (model.box.hasKey) model.box.model else lang.t("Kein OpenRouter Schlüssel"), color = Palette.muted, fontSize = 13.sp)
            }
        }
    }
}

@Composable
private fun SoftwarePage(model: AppModel) {
    val lang = LocalLang.current
    val autoUpdate by model.settings.autoUpdate.flow.collectAsState()
    val scope = rememberCoroutineScope()
    Section(lang.t("Software"))
    Text("DriveDeck ${model.box.version}", color = Palette.text, fontSize = 26.sp, fontWeight = FontWeight.Light)
    Spacer(Modifier.height(12.dp))
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Tile(lang.t("Nach Updates suchen"), "") { scope.launch { model.checkUpdate(manual = true) } }
        Tile(lang.t("Update-Suche"), lang.t(if (autoUpdate) "An" else "Aus"), on = autoUpdate) { model.settings.autoUpdate.value = !autoUpdate }
    }
}

@Composable
private fun SystemPage(model: AppModel) {
    val lang = LocalLang.current
    Section(lang.t("System"))
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Tile(lang.t("Android"), lang.t("Einstellungen")) { model.apps.openSystem("settings") }
        Tile(lang.t("Box"), lang.t("Startbildschirm")) {
            if (!model.apps.openSystem("launcher")) model.show(lang.t("Nicht gefunden"))
        }
    }
}

/** A newer release: install, later or skip this version. */
@Composable
fun UpdateSheet(model: AppModel) {
    val lang = LocalLang.current
    val update = model.update ?: return
    val first = remember { FocusRequester() }
    Column(Modifier.fillMaxSize().background(Color(0xFA111214)).padding(26.dp)) {
        Text(lang.t("Update"), color = Palette.text, fontSize = 20.sp, fontWeight = FontWeight.Medium)
        Spacer(Modifier.height(10.dp))
        Text(lang.t("Version {0} ist verfügbar, installiert ist {1}.", update.optString("version"), update.optString("current")),
            color = Palette.text, fontSize = 16.sp)
        Text(update.optString("notes").take(600), color = Palette.muted, fontSize = 12.sp, modifier = Modifier.padding(vertical = 8.dp))
        model.updatePercent?.let { Text("$it %", color = Palette.text, fontSize = 15.sp) }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Tile(lang.t("Installieren"), "", Modifier.focusRequester(first)) { model.installUpdate() }
            Tile(lang.t("Später"), "") { model.sheet = Sheet.None }
            Tile(lang.t("Diese Version überspringen"), "") { model.skipUpdate() }
        }
    }
    FocusOnShow(first)
}

val CAR_TYPES = listOf(
    "concept011" to "Concept 011",
    "concept" to "Concept",
    "small" to "Kleinwagen",
    "sedan" to "Limousine",
    "sport" to "Sportlimousine",
    "suv" to "SUV",
    "suvLarge" to "SUV groß",
    "van" to "Van",
)

val PAINTS = listOf(
    "silver" to "Silber",
    "white" to "Perlweiß",
    "black" to "Schwarz",
    "blue" to "Tiefblau",
    "red" to "Rot",
)

private fun qrCode(text: String, size: Int): ImageBitmap {
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, size, size)
    val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.RGB_565)
    for (x in 0 until size) {
        for (y in 0 until size) {
            bmp.setPixel(x, y, if (matrix[x, y]) android.graphics.Color.BLACK else android.graphics.Color.WHITE)
        }
    }
    return bmp.asImageBitmap()
}
