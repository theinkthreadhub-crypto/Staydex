package com.aghanya.setuadmin

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Call
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

suspend fun AppState.loadTickets() { tickets = api.call("tickets").optJSONArray("tickets").objects() }

@Composable
fun TicketsScreen(app: AppState) {
    var show by remember { mutableStateOf("open") }
    var loaded by remember { mutableStateOf(false) }
    LaunchedEffect(app.tick) {
        while (true) { runCatching { app.loadTickets(); loaded = true }.onFailure { if (!loaded) app.fail(it) }; delay(20000) }
    }
    val list = app.tickets.filter { it.str("status") == show }
    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { Header("Support", if (app.unread > 0) plural(app.unread.toLong(), "unread ticket") else "All caught up") }
        item {
            Segmented(listOf("open" to "Open ${app.tickets.count { it.str("status") == "open" }}", "resolved" to "Resolved"), show) { show = it }
        }
        if (!loaded) item { Loading() }
        else if (list.isEmpty()) item { Empty(Icons.Rounded.Forum, if (show == "open") "No open tickets" else "Nothing here", "Problems that clients send from HoReCa One (Help & Support) show here.") }
        else item {
            SCard(padding = 6.dp) {
                list.forEachIndexed { i, t ->
                    if (i > 0) Divider()
                    val msgs = t.optJSONArray("msgs").objects()
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable { app.go(Screen.Ticket(t.str("id"))) }.padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(t.str("subject"), style = MaterialTheme.typography.titleMedium, color = T.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("${t.str("hotel_name").ifEmpty { t.str("code") }} · ${ago(t.optLong("updated"))}", style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 1)
                            msgs.lastOrNull()?.let {
                                Text((if (it.str("by") == "admin") "You: " else "") + it.str("text"), style = MaterialTheme.typography.bodySmall, color = T.sub,
                                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                        if (t.optInt("unread_admin") > 0) Box(Modifier.padding(start = 8.dp).size(10.dp).clip(CircleShape).background(T.accent))
                    }
                }
            }
        }
    }
}

@Composable
fun TicketScreen(app: AppState, id: String) {
    val scope = rememberCoroutineScope()
    val t = app.tickets.firstOrNull { it.str("id") == id }
    var text by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val code = t?.str("code") ?: ""
    LaunchedEffect(id) {
        if (code.isNotEmpty()) runCatching { app.api.call("tickets", JSONObject().put("code", code).put("read", true)); app.loadTickets(); app.refresh() }
    }
    val msgs = t?.optJSONArray("msgs").objects()
    LaunchedEffect(msgs.size) { if (msgs.isNotEmpty()) listState.scrollToItem(msgs.size - 1) }

    suspend fun put(status: String?) {
        val b = JSONObject().put("code", code).put("id", id).put("reply", text.trim())
        if (status != null) b.put("status", status)
        app.api.call("ticket", b)
        text = ""; app.loadTickets()
    }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        val c = app.client(code)
        TopBar(app, t?.str("subject") ?: "Ticket", c?.name ?: code) {
            if (c != null && c.phone.isNotEmpty()) RoundIcon(Icons.Rounded.Call, "Call") { app.dial(c.phone) }
        }
        if (t == null) { Loading(); return@Column }
        LazyColumn(Modifier.weight(1f), state = listState, contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(msgs) { m ->
                val mine = m.str("by") == "admin"
                Row(Modifier.fillMaxWidth(), horizontalArrangement = if (mine) Arrangement.End else Arrangement.Start) {
                    Column(Modifier.widthIn(max = 300.dp).clip(RoundedCornerShape(20.dp)).background(if (mine) T.accent else T.card).padding(horizontal = 14.dp, vertical = 10.dp)) {
                        Text(m.str("text"), style = MaterialTheme.typography.bodyMedium, color = if (mine) Color.White else T.text)
                        Spacer(Modifier.height(2.dp))
                        Text(dateTimeText(m.optLong("at")), style = MaterialTheme.typography.labelSmall, color = if (mine) Color.White.copy(alpha = 0.75f) else T.sub)
                    }
                }
            }
        }
        Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Field(text, { text = it }, "Write a reply", Modifier.weight(1f))
                Spacer(Modifier.width(8.dp))
                RoundIcon(Icons.AutoMirrored.Rounded.Send, "Send") {
                    if (text.isNotBlank() && !busy) scope.launch { app.act({ busy = it }) { put(null); app.ok("Reply sent") } }
                }
            }
            Spacer(Modifier.height(8.dp))
            val open = t.str("status") == "open"
            PillButton(if (open) "Mark resolved" else "Reopen", Modifier.fillMaxWidth(), if (open) Btn.Success else Btn.Secondary,
                Icons.Rounded.CheckCircle, busy = busy, height = 46.dp) {
                scope.launch { app.act({ busy = it }) { put(if (open) "resolved" else "open"); app.ok(if (open) "Ticket resolved" else "Ticket reopened") } }
            }
        }
    }
}
