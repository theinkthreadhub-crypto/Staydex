package com.aghanya.setuadmin

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Storefront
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

val Filters = listOf("all" to "All", "live" to "Live now", "expiring" to "Expiring", "expired" to "Expired", "trial" to "Trial",
    "stale" to "Not syncing", "offline" to "Offline", "suspended" to "Suspended")

fun Client.matches(f: String) = when (f) {
    "live" -> online
    "expiring" -> state == State.Expiring
    "expired" -> state == State.Expired
    "trial" -> state == State.Trial
    "stale" -> stale && state != State.Suspended
    "offline" -> offline
    "suspended" -> state == State.Suspended
    else -> true
}

@Composable
fun ClientsScreen(app: AppState) {
    var q by remember { mutableStateOf("") }
    val list = app.clients.filter { it.matches(app.filter) }.filter {
        q.isBlank() || listOf(it.name, it.code, it.owner, it.phone).any { s -> s.contains(q.trim(), ignoreCase = true) }
    }.sortedBy { it.name.lowercase() }

    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { Header("Clients", plural(app.clients.size.toLong(), "client")) { RoundIcon(Icons.Rounded.Add, "New client") { app.go(Screen.NewClient) } } }
        item { Field(q, { q = it }, "Search name, code, owner or mobile", leading = Icons.Rounded.Search) }
        item {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Filters.forEach { (k, l) ->
                    val n = app.clients.count { it.matches(k) }
                    Chip(if (k == "all") l else "$l $n", app.filter == k) { app.filter = k }
                }
            }
        }
        if (!app.loaded) item { Loading() }
        else if (list.isEmpty()) item { Empty(Icons.Rounded.Storefront, "No clients here", "Change the filter or the search, or add a new client.") }
        else item {
            SCard(padding = 6.dp) {
                list.forEachIndexed { i, c ->
                    if (i > 0) Divider()
                    ClientRow(c) { app.go(Screen.Client(c.code)) }
                }
            }
        }
    }
}

fun Client.planLine(): String = when {
    lifetime -> "Lifetime licence"
    until <= 0 -> "No end date"
    daysLeft < 0 -> "Ended " + if (daysLeft == -1L) "yesterday" else "${-daysLeft} days ago"
    else -> plural(daysLeft, "day") + " left"
}

fun Client.syncLine(): String = when {
    offline -> "Offline · no internet"
    online -> "Live · synced ${ago(seen)}"
    seen == 0L -> "Not synced yet"
    else -> "Synced ${ago(seen)}"
}

@Composable
fun ClientRow(c: Client, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable { onClick() }.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(T.muted), contentAlignment = Alignment.Center) {
            Text(c.name.take(1).uppercase(), style = MaterialTheme.typography.titleMedium, color = T.text)
            Box(Modifier.align(Alignment.BottomEnd).padding(3.dp).size(10.dp).clip(CircleShape)
                .background(if (c.online) T.success else if (c.stale && !c.offline) T.warning else T.sub.copy(alpha = 0.4f)))
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(c.name, style = MaterialTheme.typography.titleMedium, color = T.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("${c.code} · ${c.typeLabel} · ${c.syncLine()}", style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Spacer(Modifier.width(8.dp))
        Column(horizontalAlignment = Alignment.End) {
            Badge(c.state.label, c.state.tone)
            Spacer(Modifier.height(4.dp))
            Text(c.planLine(), style = MaterialTheme.typography.bodySmall, color = if (c.daysLeft < 0 && !c.lifetime) T.danger else T.sub)
        }
    }
}
