package com.koray.tboxtesla.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A panel over the map, takes the focus when it opens. */
@Composable
fun SheetFrame(title: String, content: @Composable (first: FocusRequester) -> Unit) {
    val first = remember { FocusRequester() }
    Column(Modifier.fillMaxSize().background(Palette.panel).padding(horizontal = 20.dp, vertical = 14.dp)) {
        Text(title, color = Palette.text, fontSize = 20.sp, fontWeight = FontWeight.Medium)
        Spacer(Modifier.height(10.dp))
        content(first)
    }
    LaunchedEffect(Unit) {
        delay(100)
        runCatching { first.requestFocus() }
    }
}

@Composable
fun Tile(title: String, subtitle: String, modifier: Modifier = Modifier, on: Boolean = false, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(14.dp)).background(if (on) Palette.accent.copy(alpha = 0.25f) else Palette.panel2)
        .pressable(onClick = onClick).padding(horizontal = 14.dp, vertical = 10.dp)) {
        Text(title, color = Palette.text, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(subtitle, color = if (on) Palette.text else Palette.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(text, color = Palette.muted, fontSize = 13.sp, modifier = Modifier.padding(top = 10.dp, bottom = 2.dp))
}

/** All apps of the box, then the settings. Enter starts an app, holding Enter pins it to the dock. */
@Composable
fun AppsSheet(model: AppModel) {
    val lang = LocalLang.current
    val dock by model.settings.dock.flow.collectAsState()
    val driveLock by model.settings.driveLock.flow.collectAsState()
    val autoUpdate by model.settings.autoUpdate.flow.collectAsState()
    val navApp by model.settings.navApp.flow.collectAsState()
    val scope = rememberCoroutineScope()
    val onOff = { on: Boolean -> lang.t(if (on) "An" else "Aus") }

    SheetFrame(lang.t("Apps")) { first ->
        LazyVerticalGrid(GridCells.Adaptive(118.dp), Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(model.installed, key = { it.pkg }) { app ->
                val index = model.installed.indexOf(app)
                Column(
                    Modifier.then(if (index == 0) Modifier.focusRequester(first) else Modifier)
                        .clip(RoundedCornerShape(14.dp)).background(if (app.pkg in dock) Palette.panel2 else Palette.bg)
                        .pressable(onLongClick = { model.togglePin(app.pkg) }) {
                            model.sheet = Sheet.None
                            model.launch(app.pkg)
                        }.padding(8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Image(app.icon, contentDescription = null, modifier = Modifier.size(44.dp))
                    Text(app.label, color = Palette.text, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                Column {
                    Text(lang.t("Lange drücken, um eine App ins Dock zu legen oder daraus zu entfernen."), color = Palette.muted, fontSize = 12.sp)
                    SectionTitle(lang.t("Einstellungen"))
                }
            }
            item { Tile(lang.t("Sprache"), lang.name) { model.nextLanguage() } }
            item { Tile(lang.t("Fahrsperre"), lang.t(if (driveLock) "An (ab 5 km/h)" else "Aus"), on = driveLock) { model.settings.driveLock.value = !driveLock } }
            item { Tile(lang.t("Navigation"), if (navApp == "waze") "Waze" else "Google Maps") {
                model.settings.navApp.value = if (navApp == "waze") "maps" else "waze"
            } }
            item { Tile(lang.t("Koppeln"), lang.t("Handy")) { model.sheet = Sheet.Pair } }
            item { Tile(lang.t("Update-Suche"), onOff(autoUpdate), on = autoUpdate) { model.settings.autoUpdate.value = !autoUpdate } }
            item { Tile(lang.t("Nach Updates suchen"), model.box.version) { scope.launch { model.checkUpdate(manual = true) } } }
            item { Tile(lang.t("Android"), lang.t("Einstellungen")) { model.apps.openSystem("settings") } }
            item { Tile(lang.t("Box"), lang.t("Startbildschirm")) {
                if (!model.apps.openSystem("launcher")) model.show(lang.t("Nicht gefunden"))
            } }
        }
    }
}

/** QR code for the phone page, the phone sends the OpenRouter key, logins and destinations. */
@Composable
fun PairSheet(model: AppModel) {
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
    SheetFrame(lang.t("Koppeln")) { first ->
        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            Box(Modifier.size(220.dp).clip(RoundedCornerShape(12.dp)).background(androidx.compose.ui.graphics.Color.White).padding(10.dp)) {
                qr?.let { Image(it, contentDescription = url, modifier = Modifier.fillMaxSize()) }
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(lang.t("Mit dem Handy scannen, dann Schlüssel und Anmeldungen dort eintragen."), color = Palette.text, fontSize = 15.sp)
                Text(url ?: error ?: "...", color = Palette.muted, fontSize = 12.sp)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Dot(model.box.hasKey)
                    Text(if (model.box.hasKey) model.box.model else lang.t("Kein OpenRouter Schlüssel"), color = Palette.muted, fontSize = 13.sp)
                }
                Spacer(Modifier.height(6.dp))
                Tile(lang.t("Schließen"), "", Modifier.focusRequester(first).fillMaxWidth(0.4f)) { model.sheet = Sheet.None }
            }
        }
    }
}

/** Car type and paint of the 3D car. */
@Composable
fun CarSheet(model: AppModel) {
    val lang = LocalLang.current
    val carType by model.settings.carType.flow.collectAsState()
    val paint by model.settings.paint.flow.collectAsState()
    SheetFrame(lang.t("Fahrzeug")) { first ->
        LazyVerticalGrid(GridCells.Adaptive(150.dp), Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item(span = { GridItemSpan(maxLineSpan) }) { SectionTitle(lang.t("Fahrzeugtyp")) }
            items(CAR_TYPES) { (id, name) ->
                Tile(lang.t(name), "", if (id == CAR_TYPES.first().first) Modifier.focusRequester(first) else Modifier, on = id == carType) {
                    model.settings.carType.value = id
                }
            }
            item(span = { GridItemSpan(maxLineSpan) }) { SectionTitle(lang.t("Lackfarbe")) }
            items(PAINTS) { (id, name) ->
                Tile(lang.t(name), "", on = id == paint) { model.settings.paint.value = id }
            }
        }
    }
}

val CAR_TYPES = listOf(
    "concept011" to "Concept 011",
    "concept" to "Concept",
    "hatchback" to "Kleinwagen",
    "sedan" to "Limousine",
    "sedanSports" to "Sportlimousine",
    "suv" to "SUV",
    "suvLuxury" to "SUV groß",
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

/** A newer release: install, later or skip this version. */
@Composable
fun UpdateSheet(model: AppModel) {
    val lang = LocalLang.current
    val update = model.update ?: return
    SheetFrame(lang.t("Update")) { first ->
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
}
