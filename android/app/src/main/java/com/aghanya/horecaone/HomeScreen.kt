package com.aghanya.horecaone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bed
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.CurrencyRupee
import androidx.compose.material.icons.rounded.Event
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Receipt
import androidx.compose.material.icons.rounded.TableRestaurant
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalTime

fun greeting(): String = when (LocalTime.now().hour) { in 4..11 -> "Good morning"; in 12..16 -> "Good afternoon"; else -> "Good evening" }

@Composable
fun HomeScreen(app: AppState) {
    val me = app.me ?: return
    val scope = rememberCoroutineScope()
    var d by remember { mutableStateOf<JSONObject?>(null) }
    var events by remember { mutableStateOf<JSONObject?>(null) }
    var err by remember { mutableStateOf("") }
    val off = app.api.route == Route.OFF

    Live(app.api.route to app.tick, 8000) {
        try {
            d = app.api.call("home"); err = ""
            if (!off && d?.optJSONObject("hotel") != null && me.can("bookings") && events == null) events = runCatching { app.api.call("events") }.getOrNull()
        } catch (e: ApiError) {
            if (e.code == 401 && !off) app.fail(e) else err = e.message
        }
    }

    // the PC-off copy keeps the numbers in "snap"
    val snap = if (off) d?.optJSONObject("snap") else d
    val book = snap?.optJSONObject("day_book")
    val hotel = snap?.optJSONObject("hotel")

    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        item {
            Header(greeting(), "${(snap?.optString("shop") ?: me.shop).ifEmpty { me.shop }} · ${me.name}") {
                ConnPill(app.api.route)
            }
        }
        if (err.isNotEmpty() && d == null) item { SCard { Text(err, color = T.danger, style = MaterialTheme.typography.bodyMedium) } }
        if (d == null && err.isEmpty()) item { Loading() }
        if (off) item {
            SCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconTile(Icons.Rounded.CloudOff, Tile.orange)
                    Spacer(Modifier.width(12.dp))
                    Column {
                        Text("Shop PC is off", style = MaterialTheme.typography.titleMedium, color = T.text)
                        Text("Numbers as of ${d?.optString("at")?.takeIf { it.isNotEmpty() && it != "null" }?.let { whenText(it) } ?: "the last update"}" + if (me.can("billing")) ". You can still make bills." else "", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                }
            }
        }
        if (book != null) item {
            SCard(onClick = if (me.can("reports") && !off) ({ app.tab = Tab.Bills }) else null) {
                Label("Today's sales")
                Text(inr(book.optLong("sales")), style = MaterialTheme.typography.displayLarge, color = T.text)
                Spacer(Modifier.height(4.dp))
                Text("${plural(book.optLong("bills"), "bill")} · GST ${inr(book.optLong("gst"))}" + (if (book.optLong("discount") > 0) " · Discount ${inr(book.optLong("discount"))}" else ""), style = MaterialTheme.typography.bodySmall, color = T.sub)
                val modes = book.optJSONArray("by_mode")
                if (modes != null && modes.length() > 0) {
                    Spacer(Modifier.height(14.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (i in 0 until modes.length()) {
                            val m = modes.optJSONArray(i) ?: continue
                            Column(Modifier.weight(1f)) {
                                Label(m.optString(0).let { if (it == "Credit") "Due" else it })
                                Text(inr(m.optLong(2)), style = MaterialTheme.typography.titleMedium, color = T.text)
                            }
                        }
                    }
                }
            }
        }
        // running tables
        val openCount = if (off) snap?.optJSONArray("open")?.length()?.toLong() ?: 0 else d?.optLong("open_orders") ?: 0
        val openAmt = if (off) snap?.optJSONArray("open").objects().sumOf { it.optLong("amount") } else d?.optLong("open_amount") ?: 0
        if (d != null) item {
            Row(Modifier.height(androidx.compose.foundation.layout.IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Stat(Modifier.weight(1f), Icons.Rounded.TableRestaurant, Tile.orange, "Running tables", "$openCount", if (openAmt > 0) inr(openAmt) + " + GST" else "None open") { if (!off) app.tab = Tab.Tables }
                val calls = if (off) (snap?.optInt("calls") ?: 0) else (d?.optJSONArray("calls")?.length() ?: 0)
                Stat(Modifier.weight(1f), Icons.Rounded.NotificationsActive, if (calls > 0) Tile.pink else Tile.teal, "Guest calls", "$calls", if (calls > 0) "Tap to see" else "All clear") { if (!off) app.tab = Tab.Tables }
            }
        }
        if (!off) d?.optJSONArray("calls").objects().takeIf { it.isNotEmpty() }?.let { calls ->
            item {
                SCard {
                    Text("Guest calls", style = MaterialTheme.typography.titleMedium, color = T.text)
                    calls.forEach { c ->
                        Row(Modifier.fillMaxWidth().padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text("${c.optString("table")} · ${callLabel(c.optString("kind"))}", style = MaterialTheme.typography.bodyLarge, color = T.text)
                                Text(c.optString("created_at").drop(11).take(5), style = MaterialTheme.typography.bodySmall, color = T.sub)
                            }
                            PillButton("Done", kind = Btn.Secondary, height = 38.dp) {
                                scope.launch {
                                    try { app.api.call("call/${c.optLong("id")}/done", JSONObject()); app.ok("Call cleared"); app.tick++ } catch (e: Exception) { app.fail(e) }
                                }
                            }
                        }
                    }
                }
            }
        }
        if (hotel != null) item {
            SCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconTile(Icons.Rounded.Bed, Tile.indigo)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Rooms", style = MaterialTheme.typography.titleMedium, color = T.text)
                        Text("${hotel.optInt("occupied")} of ${hotel.optInt("rooms")} occupied · tonight ${inr(hotel.optLong("tonight"))}", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                }
                Spacer(Modifier.height(12.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Mini(Modifier.weight(1f), "Free", hotel.optInt("available"), T.success)
                    Mini(Modifier.weight(1f), "Arrivals", hotel.optInt("arrivals"), T.accent)
                    Mini(Modifier.weight(1f), "Leaving", hotel.optInt("departures"), T.warning)
                    Mini(Modifier.weight(1f), "Cleaning", hotel.optInt("cleaning"), T.sub)
                }
            }
        }
        events?.let { ev ->
            val list = ev.optJSONArray("events").objects().take(5)
            if (ev.optJSONArray("halls")?.length() ?: 0 > 0) item {
                SCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconTile(Icons.Rounded.Event, Tile.purple)
                        Spacer(Modifier.width(12.dp))
                        Text("Banquet & events", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                    }
                    if (list.isEmpty()) Text("No events in the next 60 days.", Modifier.padding(top = 10.dp), style = MaterialTheme.typography.bodySmall, color = T.sub)
                    list.forEach { e ->
                        Row(Modifier.fillMaxWidth().padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(e.optString("title"), style = MaterialTheme.typography.bodyLarge, color = T.text)
                                Text("${e.optString("day").takeLast(5)} · ${e.optString("start")} · ${e.optString("hall")} · ${e.optInt("guests")} guests", style = MaterialTheme.typography.bodySmall, color = T.sub)
                            }
                            val st = e.optString("status")
                            Badge(st.replaceFirstChar { it.uppercase() }.replace("Done", "Billed"), when (st) { "confirmed", "done" -> Tone.Success; "tentative" -> Tone.Warning; else -> Tone.Neutral })
                        }
                    }
                }
            }
        }
        if (off) {
            val appBills = d?.optJSONObject("app")
            if (appBills != null && appBills.optInt("bills") > 0) item {
                SCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconTile(Icons.Rounded.Receipt, Tile.green)
                        Spacer(Modifier.width(12.dp))
                        Column {
                            Text("Bills made in the app", style = MaterialTheme.typography.titleMedium, color = T.text)
                            Text("${appBills.optInt("bills")} · ${inr(appBills.optLong("total"))} · they go to the PC when it is on", style = MaterialTheme.typography.bodySmall, color = T.sub)
                        }
                    }
                }
            }
        }
        if (d != null && book == null && !off) item {
            SCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconTile(Icons.Rounded.CurrencyRupee, Tile.blue)
                    Spacer(Modifier.width(12.dp))
                    Text("Take orders from Tables. Sales numbers are for the owner and managers.", style = MaterialTheme.typography.bodyMedium, color = T.sub)
                }
            }
        }
    }
}

fun callLabel(kind: String) = when (kind) { "waiter" -> "Call waiter"; "water" -> "Water"; "bill" -> "Bill please"; else -> kind.replaceFirstChar { it.uppercase() } }

@Composable
fun ConnPill(r: Route) {
    val (icon, text, c) = when (r) {
        Route.LAN -> Triple(Icons.Rounded.Wifi, "Wi-Fi", T.success)
        Route.CLOUD -> Triple(Icons.Rounded.Public, "Internet", T.accent)
        Route.OFF -> Triple(Icons.Rounded.CloudOff, "PC off", T.warning)
    }
    Row(
        Modifier.padding(bottom = 6.dp).then(Modifier),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = c, modifier = Modifier.padding(end = 4.dp).width(16.dp))
        Text(text, style = MaterialTheme.typography.labelMedium, color = c)
    }
}

@Composable
fun Stat(modifier: Modifier, icon: ImageVector, color: Color, label: String, value: String, sub: String, onClick: () -> Unit) {
    SCard(modifier.fillMaxHeight(), onClick = onClick) {
        IconTile(icon, color)
        Spacer(Modifier.height(12.dp))
        Text(value, style = MaterialTheme.typography.headlineLarge, color = T.text)
        Text(label, style = MaterialTheme.typography.labelMedium, color = T.sub)
        if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.bodySmall, color = T.sub)
    }
}

@Composable
private fun Mini(modifier: Modifier, label: String, n: Int, c: Color) {
    Column(modifier, horizontalAlignment = Alignment.Start) {
        Text("$n", style = MaterialTheme.typography.titleLarge, color = c)
        Label(label)
    }
}

@Suppress("unused")
private fun JSONArray?.size() = this?.length() ?: 0
