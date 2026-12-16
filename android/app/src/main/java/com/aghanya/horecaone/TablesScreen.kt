package com.aghanya.horecaone

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.TableRestaurant
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.time.Duration
import java.time.LocalDateTime

@Composable
fun TablesScreen(app: AppState) {
    var d by remember { mutableStateOf<JSONObject?>(null) }
    var area by remember { mutableStateOf("All") }
    var err by remember { mutableStateOf("") }
    if (app.api.route == Route.OFF) {
        Column { Header("Tables"); Empty(Icons.Rounded.CloudOff, "Shop PC is off", "Tables and KOTs need the shop PC. Turn it on with HoReCa One open.") }
        return
    }
    Live(app.tick, 5000) {
        try { d = app.api.call("tables"); err = "" } catch (e: ApiError) { if (e.code == 401) app.fail(e) else err = e.message }
    }
    val tables = d?.optJSONArray("tables").objects()
    val areas = listOf("All") + tables.map { it.optString("area") }.filter { it.isNotEmpty() }.distinct()
    val shown = tables.filter { area == "All" || it.optString("area") == area }
    val busy = tables.count { !it.isNull("order_id") }
    val calls = d?.optJSONArray("calls").objects().groupBy { it.optString("table") }

    LazyVerticalGrid(GridCells.Adaptive(104.dp), contentPadding = ScreenPad, horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item(span = { GridItemSpan(maxLineSpan) }) { Header("Tables", if (d == null) "" else "$busy of ${tables.size} running") }
        if (areas.size > 2) item(span = { GridItemSpan(maxLineSpan) }) {
            androidx.compose.foundation.lazy.LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(areas.size) { i -> Chip(areas[i], areas[i] == area) { area = areas[i] } }
            }
        }
        if (d == null) item(span = { GridItemSpan(maxLineSpan) }) { if (err.isNotEmpty()) SCard { Text(err, color = T.danger) } else Loading() }
        if (d != null && tables.isEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { Empty(Icons.Rounded.TableRestaurant, "No tables yet", "Add tables on the shop PC (Settings → Tables).") }
        items(shown, key = { it.optLong("id") }) { t ->
            val open = !t.isNull("order_id")
            val call = calls[t.optString("name")]
            SCard(onClick = { app.go(Screen.Order(t.optLong("id"), t.optString("name"))) }, padding = 14.dp) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(t.optString("name"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                    if (call != null) androidx.compose.foundation.layout.Box(Modifier.size(10.dp).clip(CircleShape).background(T.danger))
                }
                Spacer(Modifier.height(6.dp))
                if (open) {
                    Text(inr(t.optLong("amount")), style = MaterialTheme.typography.titleMedium, color = T.accent, maxLines = 1)
                    Text(since(t.optString("opened_at")), style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 1)
                } else {
                    Text("Free", style = MaterialTheme.typography.titleMedium, color = T.success)
                    Text(if (t.optInt("seats") > 0) plural(t.optLong("seats"), "seat") else t.optString("area"), style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 1)
                }
                val tags = buildList {
                    if (t.optInt("unsent") > 0) add("Not sent" to Tone.Warning)
                    if (t.optInt("pending_qr") > 0) add("QR order" to Tone.Primary)
                    call?.firstOrNull()?.let { add(callLabel(it.optString("kind")) to Tone.Danger) }
                }
                if (tags.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { tags.take(2).forEach { (s, tone) -> Badge(s, tone) } }
                }
            }
        }
    }
}

fun since(iso: String): String = runCatching {
    val m = runCatching { Duration.between(java.time.OffsetDateTime.parse(iso).toInstant(), java.time.Instant.now()).toMinutes() }
        .getOrElse { Duration.between(LocalDateTime.parse(iso.take(19)), LocalDateTime.now()).toMinutes() }
    if (m < 60) "${m.coerceAtLeast(0)} min" else "${m / 60} h ${m % 60} min"
}.getOrDefault("")
