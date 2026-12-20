package com.aghanya.setuadmin

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Backup
import androidx.compose.material.icons.rounded.CloudSync
import androidx.compose.material.icons.rounded.Headset
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Print
import androidx.compose.material.icons.rounded.ScreenShare
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

/** RustDesk's Android app (for full-screen help). */
private const val RUSTDESK_PKG = "com.carriez.flutter_hbb"

/**
 * Remote support for one client. Works only after the shop presses Help → "Allow remote support" on the PC and
 * reads out its 6-digit code. Everything is done by the PC itself; secrets and bills are never reachable.
 */
@Composable
fun RemoteScreen(app: AppState, code: String) {
    val scope = rememberCoroutineScope()
    val c = app.client(code)
    var pin by remember { mutableStateOf("") }
    var on by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var tab by remember { mutableStateOf("overview") }
    var overview by remember { mutableStateOf<JSONObject?>(null) }
    var settings by remember { mutableStateOf<List<Pair<String, String>>>(emptyList()) }
    var errors by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var msg by remember { mutableStateOf("") }
    var edit by remember { mutableStateOf<Pair<String, String>?>(null) }

    suspend fun cmd(name: String, args: JSONObject = JSONObject()): JSONObject {
        try {
            return app.api.call("support", JSONObject().put("code", code).put("pin", pin).put("cmd", name).put("args", args))
        } catch (e: ApiError) {
            if (e.tag == "NO_SESSION") on = false
            throw e
        }
    }
    suspend fun load(which: String) {
        when (which) {
            "overview" -> overview = cmd("overview")
            "settings" -> settings = cmd("settings").optJSONArray("settings").let { a ->
                if (a == null) emptyList() else (0 until a.length()).map { a.getJSONArray(it).let { p -> p.optString(0) to p.optString(1) } }
            }
            "errors" -> errors = cmd("errors").optJSONArray("errors").objects()
        }
    }
    fun act(label: String, block: suspend () -> Unit) = scope.launch { app.act({ busy = it }) { block(); if (label.isNotEmpty()) app.ok(label) } }

    Column(Modifier.statusBarsPadding().imePadding()) {
        TopBar(app, "Remote support", c?.name ?: code)
        LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (!on) {
                item {
                    SCard {
                        IconTile(Icons.Rounded.Headset, Tile.blue)
                        Spacer(Modifier.height(12.dp))
                        Text("Ask the shop for the code", style = MaterialTheme.typography.titleLarge, color = T.text)
                        Text("On the counter PC: Help → Remote support → Allow remote support. They read you a 6-digit code. It works for 30 minutes and they can stop it any time.",
                            style = MaterialTheme.typography.bodyMedium, color = T.sub)
                        Spacer(Modifier.height(14.dp))
                        Field(pin, { pin = it.filter(Char::isDigit).take(6) }, "6-digit code", keyboard = KeyboardType.NumberPassword, big = true, leading = Icons.Rounded.Shield,
                            onDone = { if (pin.length == 6) act("Connected") { load("overview"); on = true } })
                        Spacer(Modifier.height(12.dp))
                        PillButton("Connect", Modifier.fillMaxWidth(), busy = busy, enabled = pin.length == 6) { act("Connected") { load("overview"); on = true } }
                    }
                }
            } else {
                item {
                    Segmented(listOf("overview" to "Overview", "settings" to "Settings", "errors" to "Errors"), tab) { t ->
                        tab = t; act("") { load(t) }
                    }
                }
                when (tab) {
                    "overview" -> {
                        item {
                            val o = overview
                            SCard {
                                if (o == null) Loading() else {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Badge("Connected", Tone.Success)
                                        Spacer(Modifier.width(8.dp))
                                        Text("${o.optInt("minutes_left")} min left", style = MaterialTheme.typography.labelMedium, color = T.sub)
                                    }
                                    Spacer(Modifier.height(8.dp))
                                    KV("Business", o.str("shop"))
                                    KV("HoReCa One", "v" + o.str("version") + " · " + o.str("edition"))
                                    KV("Database", "${o.optDouble("database_mb")} MB")
                                    KV("Bills today", "${o.optInt("bills_today")}")
                                    KV("Waiting to sync", "${o.optInt("bills_waiting_to_sync")}", color = if (o.optInt("bills_waiting_to_sync") > 20) T.warning else T.text)
                                    KV("Last cloud sync", o.str("last_cloud_sync").take(16).replace('T', ' ').ifEmpty { "never" })
                                    if (o.str("cloud_error").isNotEmpty()) KV("Cloud error", o.str("cloud_error"), color = T.danger)
                                    KV("Last PC backup", o.str("last_local_backup").ifEmpty { "none" })
                                    KV("Last cloud copy", o.str("last_cloud_full_copy").take(16).replace('T', ' ').ifEmpty { "none" })
                                    KV("Errors, last 24 h", "${o.optInt("errors_last_24h")}", color = if (o.optInt("errors_last_24h") > 0) T.danger else T.text)
                                    KV("Bill printer", o.str("bill_printer").ifEmpty { "not set" })
                                    KV("KOT printer", o.str("kot_printer").ifEmpty { "same as bill" })
                                    KV("Printers on PC", o.optJSONArray("printers_on_pc").strings().joinToString(", ").ifEmpty { "none found" })
                                    KV("WhatsApp", o.str("whatsapp").ifEmpty { "—" })
                                }
                            }
                        }
                        item {
                            SCard(padding = 6.dp) {
                                Line(Icons.Rounded.CloudSync, Tile.blue, "Sync now", "Send waiting bills to the cloud", "") { act("Sync done") { cmd("sync_now"); load("overview") } }
                                Divider()
                                Line(Icons.Rounded.Backup, Tile.green, "Back up now", "Copy on the PC now, cloud copy within an hour", "") { act("Backup taken") { cmd("backup_now"); load("overview") } }
                                Divider()
                                Line(Icons.Rounded.Print, Tile.orange, "Test print", "On the bill printer", "") { act("Test print sent") { cmd("test_print") } }
                            }
                        }
                        item {
                            SCard {
                                Text("Message on their screen", style = MaterialTheme.typography.titleMedium, color = T.text)
                                Spacer(Modifier.height(8.dp))
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Field(msg, { msg = it.take(300) }, "e.g. Please switch the printer on", Modifier.weight(1f))
                                    Spacer(Modifier.width(8.dp))
                                    RoundIcon(Icons.AutoMirrored.Rounded.Send, "Send") {
                                        if (msg.isNotBlank()) act("Message shown") { cmd("message", JSONObject().put("text", msg.trim())); msg = "" }
                                    }
                                }
                            }
                        }
                    }
                    "settings" -> {
                        edit?.let { (k, v) ->
                            item {
                                var value by remember(k) { mutableStateOf(v) }
                                SCard {
                                    Text(k, style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace), color = T.text)
                                    Spacer(Modifier.height(8.dp))
                                    Field(value, { value = it.take(2000) }, "Value")
                                    Spacer(Modifier.height(10.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        PillButton("Cancel", Modifier.weight(1f), Btn.Secondary, height = 46.dp) { edit = null }
                                        PillButton("Save on PC", Modifier.weight(1f), busy = busy, height = 46.dp) {
                                            act("Saved on the PC") { cmd("set_setting", JSONObject().put("key", k).put("value", value)); edit = null; load("settings") }
                                        }
                                    }
                                }
                            }
                        }
                        item {
                            SCard(padding = 6.dp) {
                                if (settings.isEmpty()) Loading()
                                settings.forEachIndexed { i, (k, v) ->
                                    if (i > 0) Divider()
                                    Column(Modifier.fillMaxWidth().clickable { edit = k to v }.padding(12.dp)) {
                                        Text(k, style = MaterialTheme.typography.labelMedium.copy(fontFamily = FontFamily.Monospace), color = T.sub)
                                        Text(v.ifEmpty { "(empty)" }, style = MaterialTheme.typography.bodyMedium, color = T.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                    }
                                }
                            }
                        }
                        item { Text("Passwords, PINs, keys, the plan and the business type are never shown or changed here.", style = MaterialTheme.typography.bodySmall, color = T.sub, modifier = Modifier.padding(horizontal = 8.dp)) }
                    }
                    "errors" -> item {
                        SCard(padding = 12.dp) {
                            if (errors.isEmpty()) Text("No errors on this PC.", style = MaterialTheme.typography.bodyMedium, color = T.sub)
                            errors.forEachIndexed { i, e ->
                                if (i > 0) Divider()
                                Column(Modifier.padding(vertical = 8.dp)) {
                                    Text("${e.str("source")} · ${e.str("at").take(16).replace('T', ' ')}", style = MaterialTheme.typography.labelMedium, color = T.sub)
                                    Text(e.str("message"), style = MaterialTheme.typography.bodyMedium, color = T.text)
                                    if (e.str("detail").isNotEmpty()) Text(e.str("detail"), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = T.sub, maxLines = 4, overflow = TextOverflow.Ellipsis)
                                }
                            }
                        }
                    }
                }
                item {
                    PillButton("End session", Modifier.fillMaxWidth(), Btn.Secondary, Icons.Rounded.LinkOff, busy = busy) {
                        act("Session ended") { runCatching { cmd("end") }; on = false; pin = ""; overview = null }
                    }
                }
            }
            item {
                SCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconTile(Icons.Rounded.ScreenShare, Tile.indigo)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Full-screen help", style = MaterialTheme.typography.titleMedium, color = T.text)
                            Text("For Windows or printer drivers. The shop presses Help → Full-screen help and reads you the RustDesk ID and password.",
                                style = MaterialTheme.typography.bodySmall, color = T.sub)
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    PillButton("Open RustDesk", Modifier.fillMaxWidth(), Btn.Secondary, height = 46.dp) {
                        val pm = app.ctx.packageManager
                        val i = pm.getLaunchIntentForPackage(RUSTDESK_PKG)
                            ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=$RUSTDESK_PKG"))
                        runCatching { app.ctx.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.onFailure { app.toast = "Install RustDesk from the Play Store" to false }
                    }
                }
            }
        }
    }
}
