package com.aghanya.setuadmin

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material.icons.rounded.EventBusy
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.HourglassBottom
import androidx.compose.material.icons.rounded.Payments
import androidx.compose.material.icons.rounded.Receipt
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import java.time.LocalTime

@Composable
fun HomeScreen(app: AppState) {
    var stats by remember { mutableStateOf<JSONObject?>(null) }
    LaunchedEffect(app.tick) { runCatching { stats = app.api.call("stats") } }
    val cs = app.clients
    val hour = LocalTime.now(IST).hour
    val hi = when { hour < 12 -> "Good morning"; hour < 17 -> "Good afternoon"; else -> "Good evening" }
    fun open(f: String) { app.filter = f; app.tab = Tab.Clients }

    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Header("Setu Pro", hi) { RoundIcon(Icons.Rounded.Add, "New client") { app.go(Screen.NewClient) } }
        }
        if (!app.loaded) { item { Loading() }; return@LazyColumn }
        item {
            val p = stats?.optJSONObject("paid30")
            SCard {
                Label("Collected in the last 30 days")
                Text(inr(p?.optLong("s") ?: 0), style = MaterialTheme.typography.displayLarge, color = T.text)
                Text(plural(p?.optLong("n") ?: 0, "payment") + " · " + plural(cs.sumOf { it.billsToday }.toLong(), "bill") + " made by clients today",
                    style = MaterialTheme.typography.bodyMedium, color = T.sub)
            }
        }
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Stat("Clients", cs.size, Icons.Rounded.Storefront, Tile.blue, Modifier.weight(1f)) { open("all") }
                    Stat("Live now", cs.count { it.online }, Icons.Rounded.Wifi, Tile.green, Modifier.weight(1f)) { open("live") }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Stat("Expiring soon", cs.count { it.state == State.Expiring }, Icons.Rounded.HourglassBottom, Tile.orange, Modifier.weight(1f)) { open("expiring") }
                    Stat("Expired", cs.count { it.state == State.Expired }, Icons.Rounded.EventBusy, Tile.pink, Modifier.weight(1f)) { open("expired") }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Stat("Not syncing", cs.count { it.stale && it.state != State.Suspended }, Icons.Rounded.CloudOff, Tile.indigo, Modifier.weight(1f)) { open("stale") }
                    Stat("Open tickets", app.unread, Icons.Rounded.Forum, Tile.purple, Modifier.weight(1f)) { app.tab = Tab.Tickets }
                }
            }
        }
        val due = cs.filter { it.state == State.Expiring || it.state == State.Expired }.sortedBy { it.until }.take(6)
        if (due.isNotEmpty()) {
            item { Label("Renewals due", Modifier.padding(start = 6.dp, top = 8.dp)) }
            item {
                SCard(padding = 6.dp) {
                    due.forEachIndexed { i, c ->
                        if (i > 0) Divider()
                        ClientRow(c) { app.go(Screen.Client(c.code)) }
                    }
                }
            }
        }
        val errs = cs.filter { it.errs > 0 }.sortedByDescending { it.errs }.take(5)
        if (errs.isNotEmpty()) {
            item { Label("Errors on counter PCs", Modifier.padding(start = 6.dp, top = 8.dp)) }
            item {
                SCard(padding = 6.dp) {
                    errs.forEachIndexed { i, c ->
                        if (i > 0) Divider()
                        Line(Icons.Rounded.Error, Tile.pink, c.name, plural(c.errs.toLong(), "open error"), "") { app.go(Screen.Client(c.code)) }
                    }
                }
            }
        }
        val recent = stats?.optJSONArray("recent").objects().take(8)
        if (recent.isNotEmpty()) {
            item { Label("Recent payments", Modifier.padding(start = 6.dp, top = 8.dp)) }
            item {
                SCard(padding = 6.dp) {
                    recent.forEachIndexed { i, p ->
                        if (i > 0) Divider()
                        Line(Icons.Rounded.Payments, Tile.green, p.str("name").ifEmpty { p.str("code") },
                            dateTimeText(p.optLong("at")) + " · " + p.str("plan"), inr(p.optLong("amount"))) { app.go(Screen.Client(p.str("code"))) }
                    }
                }
            }
        }
    }
}

@Composable
fun Stat(label: String, n: Int, icon: ImageVector, color: Color, modifier: Modifier, onClick: () -> Unit) {
    SCard(modifier.height(118.dp), onClick = onClick) {
        IconTile(icon, color)
        Spacer(Modifier.weight(1f))
        Text("$n", style = MaterialTheme.typography.headlineLarge, color = T.text)
        Text(label, style = MaterialTheme.typography.labelMedium, color = T.sub, maxLines = 1)
    }
}

/** A tappable list row: icon tile, title, grey line, value on the right. */
@Composable
fun Line(icon: ImageVector, color: Color, title: String, sub: String, value: String, onClick: (() -> Unit)? = null) {
    Row(
        Modifier.fillMaxWidth().clip(CardShape).then(if (onClick != null) Modifier.clickable { onClick() } else Modifier).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconTile(icon, color)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = T.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (value.isNotEmpty()) Text(value, style = MaterialTheme.typography.titleMedium, color = T.text)
    }
}
