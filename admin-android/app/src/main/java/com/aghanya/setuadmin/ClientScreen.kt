package com.aghanya.setuadmin

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Call
import androidx.compose.material.icons.rounded.Chat
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Headset
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Payments
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Back arrow + title row used by every inner screen. */
@Composable
fun TopBar(app: AppState, title: String, sub: String = "", action: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 16.dp, top = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { app.back() }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleLarge, color = T.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.labelMedium, color = T.sub, maxLines = 1)
        }
        action?.invoke()
    }
}

@Composable
fun ClientScreen(app: AppState, code: String) {
    val scope = rememberCoroutineScope()
    val c = app.client(code)
    var info by remember { mutableStateOf<JSONObject?>(null) }
    var reload by remember { mutableStateOf(0) }
    LaunchedEffect(code, reload) { runCatching { info = app.api.call("hotel", JSONObject().put("code", code)) }.onFailure { app.fail(it) } }

    Column(Modifier.statusBarsPadding().imePadding()) {
        TopBar(app, c?.name ?: code, if (c != null) "${c.code} · ${c.typeLabel}" else code) {
            RoundIcon(Icons.Rounded.Refresh, "Reload") { reload++; scope.launch { runCatching { app.refresh() } } }
        }
        if (c == null) { Loading(); return@Column }
        LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                SCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Badge(c.state.label, c.state.tone)
                        Spacer(Modifier.width(8.dp))
                        if (c.offline) Badge("Offline hotel") else if (c.online) Badge("Live", Tone.Success)
                    }
                    Spacer(Modifier.height(10.dp))
                    Text(c.planLine(), style = MaterialTheme.typography.headlineLarge, color = if (c.daysLeft < 0 && !c.lifetime) T.danger else T.text)
                    Text(if (c.lifetime) "Never ends" else "Plan ends ${dateText(c.until)}",
                        style = MaterialTheme.typography.bodyMedium, color = T.sub)
                    Spacer(Modifier.height(14.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        PillButton("Call", Modifier.weight(1f), Btn.Secondary, Icons.Rounded.Call, height = 46.dp) { app.dial(c.phone) }
                        PillButton("WhatsApp", Modifier.weight(1f), Btn.Secondary, Icons.Rounded.Chat, height = 46.dp) { app.whatsapp(c.phone) }
                    }
                    if (c.state == State.Expiring || c.state == State.Expired) {
                        Spacer(Modifier.height(8.dp))
                        PillButton("Send renewal reminder", Modifier.fillMaxWidth(), Btn.Ghost, Icons.Rounded.NotificationsActive, height = 44.dp) {
                            app.whatsapp(c.phone, "Namaste ${c.owner.ifEmpty { "ji" }}, your HoReCa One plan for ${c.name} " +
                                (if (c.daysLeft < 0) "ended on ${dateText(c.until)}" else "ends on ${dateText(c.until)}") +
                                ". Please renew to keep billing running without a break. Call $HELP for help. – Setu Pro")
                        }
                    }
                }
            }
            item { LiveCard(c, info) }
            item { RenewCard(app, c) { reload++ } }
            item {
                val plan = info?.optJSONObject("plan")
                SCard(onClick = { app.go(Screen.PlanKey(code)) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconTile(Icons.Rounded.Tune, Tile.purple)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Features & business type", style = MaterialTheme.typography.titleMedium, color = T.text)
                            val ed = Editions.firstOrNull { it.first == plan?.str("edition") }?.second
                            val n = plan?.optJSONArray("features")?.length() ?: 0
                            Text(if (plan == null) "No plan key yet: basic only" else "$ed · ${if (n == 0) "basic only" else plural(n.toLong(), "feature")}",
                                style = MaterialTheme.typography.bodySmall, color = T.sub)
                        }
                        Icon(Icons.Rounded.ChevronRight, null, tint = T.sub)
                    }
                }
            }
            item {
                SCard(onClick = { app.go(Screen.Remote(code)) }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconTile(Icons.Rounded.Headset, Tile.blue)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Remote support", style = MaterialTheme.typography.titleMedium, color = T.text)
                            Text("Check and fix their PC with the shop's 6-digit code", style = MaterialTheme.typography.bodySmall, color = T.sub)
                        }
                        Icon(Icons.Rounded.ChevronRight, null, tint = T.sub)
                    }
                }
            }
            item { ProfileCard(app, c) }
            val pays = info?.optJSONArray("payments").objects()
            item { Label("Payments", Modifier.padding(start = 6.dp, top = 8.dp)) }
            item {
                SCard(padding = 6.dp) {
                    if (info == null) Loading()
                    else if (pays.isEmpty()) Text("No payment recorded yet.", Modifier.padding(12.dp), style = MaterialTheme.typography.bodyMedium, color = T.sub)
                    else pays.forEachIndexed { i, p ->
                        if (i > 0) Divider()
                        Line(Icons.Rounded.Payments, Tile.green, inr(p.optLong("amount")),
                            "${dateTimeText(p.optLong("at"))} · +${p.optInt("days")} days · ${p.str("plan")}", "")
                    }
                }
            }
            item { ControlsCard(app, c) { reload++ } }
            item { StatusCard(app, c) { reload++ } }
        }
    }
}

@Composable
private fun LiveCard(c: Client, info: JSONObject?) {
    SCard {
        Label("Live status")
        Spacer(Modifier.height(8.dp))
        Row {
            Column(Modifier.weight(1f)) {
                Text("${c.billsToday}", style = MaterialTheme.typography.headlineLarge, color = T.text)
                Text("bills today", style = MaterialTheme.typography.labelMedium, color = T.sub)
            }
            Column(Modifier.weight(1f)) {
                Text("${c.bills7}", style = MaterialTheme.typography.headlineLarge, color = T.text)
                Text("bills in 7 days", style = MaterialTheme.typography.labelMedium, color = T.sub)
            }
        }
        Spacer(Modifier.height(12.dp))
        val days = c.last7()
        val max = (days.maxOrNull() ?: 0).coerceAtLeast(1)
        Row(Modifier.fillMaxWidth().height(56.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.Bottom) {
            days.forEachIndexed { i, n ->
                Box(Modifier.weight(1f).fillMaxHeight((0.08f + 0.92f * n / max).coerceAtMost(1f)).clip(RoundedCornerShape(6.dp))
                    .background(if (i == days.lastIndex) T.accent else T.accent.copy(alpha = 0.3f)))
            }
        }
        Spacer(Modifier.height(10.dp))
        KV("Counter PC", c.syncLine(), color = if (c.stale) T.warning else T.text)
        c.idleDays?.let { KV("Last bill", if (it <= 0) "Today" else plural(it, "day") + " ago", color = if (it >= 3) T.warning else T.text) }
        if (c.version.isNotEmpty()) KV("App version", c.version)
        if (c.errs > 0) KV("Open errors", "${c.errs}", color = T.danger)
        val iid = c.iid.ifEmpty { info?.optJSONObject("counter")?.str("installId") ?: "" }
        if (iid.isNotEmpty()) KV("Install ID", iid)
        info?.let { KV("WhatsApp credits", "${it.optInt("waCredits")}") }
    }
}

@Composable
private fun RenewCard(app: AppState, c: Client, done: () -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var opId by remember { mutableStateOf(app.api.opId()) }
    var key by remember { mutableStateOf("") }
    SCard {
        Text("Renew", style = MaterialTheme.typography.titleMedium, color = T.text)
        Spacer(Modifier.height(10.dp))
        if (c.offline) {
            var plan by remember { mutableStateOf("1y") }
            Segmented(LicPlans.map { it.first to it.second.replace(" months", " mo").replace(" month", " mo") }, plan) { plan = it; opId = app.api.opId() }
            Spacer(Modifier.height(12.dp))
            PillButton("Make renewal key", Modifier.fillMaxWidth(), icon = Icons.Rounded.Key, busy = busy) {
                scope.launch {
                    app.act({ busy = it }) {
                        val r = app.api.call("offline/renew", JSONObject().put("code", c.code).put("opId", opId).put("licPlan", plan))
                        key = r.str("key"); opId = app.api.opId()
                        app.ok("Renewal key ready: ${r.str("label")}"); app.refresh(); done()
                    }
                }
            }
            if (key.isNotEmpty()) {
                Spacer(Modifier.height(12.dp))
                KeyBox(app, key, c.phone, "Your HoReCa One renewal key for ${c.name}:\n$key\nEnter it on the counter PC: Settings → Licence.")
            }
        } else {
            var days by remember { mutableStateOf(365) }
            var amount by remember { mutableStateOf("") }
            Segmented(listOf(30 to "1 mo", 90 to "3 mo", 180 to "6 mo", 365 to "1 year"), days) { days = it; opId = app.api.opId() }
            Spacer(Modifier.height(10.dp))
            Field(amount, { amount = it.filter(Char::isDigit).take(7); opId = app.api.opId() }, "Amount received (₹)", keyboard = KeyboardType.Number)
            Spacer(Modifier.height(6.dp))
            Text("Adds $days days to the plan" + if (c.until > System.currentTimeMillis()) " (new end ${dateText(c.until + days * DAY)})." else " from today.",
                style = MaterialTheme.typography.bodySmall, color = T.sub)
            Spacer(Modifier.height(12.dp))
            PillButton("Renew and record payment", Modifier.fillMaxWidth(), Btn.Success, busy = busy) {
                scope.launch {
                    app.act({ busy = it }) {
                        app.api.call("hotel", JSONObject().put("code", c.code).put("opId", opId)
                            .put("update", JSONObject().put("days", days).put("amount", amount.toIntOrNull() ?: 0)))
                        opId = app.api.opId(); amount = ""
                        app.ok("Renewed for $days days"); app.refresh(); done()
                    }
                }
            }
        }
    }
}

@Composable
fun KeyBox(app: AppState, key: String, phone: String, message: String) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(T.muted).padding(14.dp)) {
        Text(key, style = MaterialTheme.typography.bodyMedium.copy(fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace), color = T.text)
        Spacer(Modifier.height(10.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PillButton("Copy", Modifier.weight(1f), Btn.Secondary, Icons.Rounded.ContentCopy, height = 42.dp) { app.copy("Key", key) }
            PillButton("WhatsApp", Modifier.weight(1f), Btn.Secondary, Icons.Rounded.Chat, height = 42.dp) { app.whatsapp(phone, message) }
            PillButton("Share", Modifier.weight(1f), Btn.Secondary, Icons.Rounded.Share, height = 42.dp) { app.share(message) }
        }
    }
}

@Composable
private fun ProfileCard(app: AppState, c: Client) {
    SCard {
        Label("Client")
        Spacer(Modifier.height(6.dp))
        KV("Owner", c.owner.ifEmpty { "—" })
        KV("Mobile", c.phone.ifEmpty { "—" })
        if (c.email.isNotEmpty()) KV("Email", c.email)
        KV("Client code", c.code)
        KV("Joined", dateText(c.created))
        if (c.tickets > 0) {
            Spacer(Modifier.height(8.dp))
            PillButton("${plural(c.tickets.toLong(), "unread ticket")}", Modifier.fillMaxWidth(), Btn.Ghost, height = 42.dp) { app.back(); app.tab = Tab.Tickets }
        }
    }
}

@Composable
private fun StatusCard(app: AppState, c: Client, done: () -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var sure by remember { mutableStateOf(false) }
    val suspended = c.status == "suspended"
    SCard {
        Text(if (suspended) "Account is suspended" else "Suspend account", style = MaterialTheme.typography.titleMedium, color = T.text)
        Text(if (suspended) "Billing is stopped for this client. Activate it again when the payment comes."
            else "Stops cloud billing and the phone app for this client. Their data is kept.", style = MaterialTheme.typography.bodySmall, color = T.sub)
        Spacer(Modifier.height(12.dp))
        PillButton(
            when { suspended -> "Activate account"; sure -> "Tap again to suspend"; else -> "Suspend" }, Modifier.fillMaxWidth(),
            if (suspended) Btn.Success else Btn.Danger, busy = busy,
        ) {
            if (!suspended && !sure) { sure = true; return@PillButton }
            scope.launch {
                app.act({ busy = it }) {
                    app.api.call("hotel", JSONObject().put("code", c.code).put("update", JSONObject().put("status", if (suspended) "active" else "suspended")))
                    sure = false; app.ok(if (suspended) "Account activated" else "Account suspended"); app.refresh(); done()
                }
            }
        }
    }
}


/** Lock / warning / message / owner password: what Super Admin can switch on the client's software. */
@Composable
private fun ControlsCard(app: AppState, c: Client, done: () -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var mode by remember { mutableStateOf("") } // lock | warn | notice | password
    var text by remember { mutableStateOf("") }
    val lv = c.o.optInt("lockv", 0)
    fun send(update: JSONObject, msg: String) = scope.launch {
        app.act({ busy = it }) {
            app.api.call("hotel", JSONObject().put("code", c.code).put("update", update))
            app.ok(msg); mode = ""; text = ""; app.refresh(); done()
        }
    }
    SCard {
        Text("Controls", style = MaterialTheme.typography.titleMedium, color = T.text)
        Text(
            when (lv) { 2 -> "Locked now: the software is stopped on every device."; 1 -> "A warning is showing in their software."; else -> "Lock or warn the software, send a message, or set a new owner password." },
            style = MaterialTheme.typography.bodySmall, color = if (lv == 2) T.danger else if (lv == 1) T.warning else T.sub,
        )
        Spacer(Modifier.height(12.dp))
        if (mode.isEmpty()) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (lv == 0) {
                    PillButton("Lock", Modifier.weight(1f), Btn.Danger, height = 42.dp) { mode = "lock" }
                    PillButton("Warning", Modifier.weight(1f), Btn.Secondary, height = 42.dp) { mode = "warn" }
                } else PillButton(if (lv == 2) "Unlock" else "Remove warning", Modifier.weight(1f), Btn.Success, busy = busy, height = 42.dp) {
                    send(JSONObject().put("lock", JSONObject().put("lv", 0)), if (lv == 2) "Unlocked" else "Warning removed")
                }
            }
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton("Message", Modifier.weight(1f), Btn.Secondary, height = 42.dp) { text = c.o.optString("notice"); mode = "notice" }
                PillButton("Owner password", Modifier.weight(1f), Btn.Secondary, height = 42.dp) { mode = "password" }
            }
        } else {
            Label(
                when (mode) {
                    "lock" -> "Message on the lock screen (e.g. Payment is due)"; "warn" -> "Warning in a red bar (the software keeps running)"
                    "notice" -> "Popup message (empty = remove)"; else -> "New temporary owner password (at least 4 characters)"
                }
            )
            Spacer(Modifier.height(8.dp))
            Field(text, { text = it.take(if (mode == "password") 40 else 300) }, if (mode == "password") "Temporary password" else "Message")
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton("Cancel", Modifier.weight(1f), Btn.Ghost, height = 42.dp) { mode = ""; text = "" }
                PillButton(
                    when (mode) { "lock" -> "Lock"; "warn" -> "Show warning"; "notice" -> "Send"; else -> "Set password" },
                    Modifier.weight(1f), if (mode == "lock") Btn.Danger else Btn.Primary, busy = busy, height = 42.dp,
                    enabled = mode != "password" || text.trim().length >= 4,
                ) {
                    val t = text.trim()
                    when (mode) {
                        "lock" -> send(JSONObject().put("lock", JSONObject().put("lv", 2).put("msg", t)), "Locked. It applies within 2 minutes when the PC is online.")
                        "warn" -> send(JSONObject().put("lock", JSONObject().put("lv", 1).put("msg", t)), "Warning set")
                        "notice" -> send(JSONObject().put("notice", t), if (t.isEmpty()) "Message removed" else "Message sent")
                        else -> send(JSONObject().put("ownerPassword", t), "Temporary password: $t — tell the owner")
                    }
                }
            }
        }
    }
}
