package com.aghanya.horecaone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.ReceiptLong
import androidx.compose.material.icons.rounded.Search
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.LocalDate

enum class Range(val label: String) { Today("Today"), Yesterday("Yesterday"), Week("7 days"), Month("Month") }

fun Range.dates(): Pair<String, String> {
    val t = LocalDate.now()
    return when (this) {
        Range.Today -> t.toString() to t.toString()
        Range.Yesterday -> t.minusDays(1).toString() to t.minusDays(1).toString()
        Range.Week -> t.minusDays(6).toString() to t.toString()
        Range.Month -> t.withDayOfMonth(1).toString() to t.toString()
    }
}

fun modeName(m: String) = if (m == "Credit") "Due" else m

@Composable
fun BillsScreen(app: AppState) {
    var range by remember { mutableStateOf(Range.Today) }
    var q by remember { mutableStateOf("") }
    var d by remember { mutableStateOf<JSONObject?>(null) }
    var err by remember { mutableStateOf("") }
    val off = app.api.route == Route.OFF

    LaunchedEffect(range, q, app.tick, app.api.route) {
        delay(if (q.isEmpty()) 0 else 350)
        try {
            d = if (off) app.api.call("home") else {
                val (f, t) = range.dates()
                app.api.call("bills?from=$f&to=$t&search=${app.api.q(q.trim())}")
            }
            err = ""
        } catch (e: ApiError) { if (e.code == 401 && !off) app.fail(e) else err = e.message }
    }
    // PC off: today's bills from the last copy + bills made in the app
    val rows = if (off) (d?.optJSONObject("app")?.optJSONArray("list").objects().map { it.put("app", true) } + d?.optJSONObject("snap")?.optJSONArray("bills").objects())
    else d?.optJSONArray("rows").objects()
    val sum = if (off) d?.optJSONObject("snap")?.optJSONObject("summary") else d?.optJSONObject("summary")
    val book = if (off) d?.optJSONObject("snap")?.optJSONObject("day_book") else d?.optJSONObject("day_book")

    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { Header("Bills", if (off) "Today · last copy from the shop PC" else range.label) }
        if (!off) {
            item { Segmented(Range.entries.map { it to it.label }, range) { range = it } }
            item { Field(q, { q = it }, "Bill no., customer or mobile", leading = Icons.Rounded.Search) }
        }
        if (sum != null) item {
            SCard {
                Row {
                    Column(Modifier.weight(1f)) {
                        Label("Sales")
                        Text(inr(sum.optLong("total")), style = MaterialTheme.typography.headlineLarge, color = T.text)
                        Text("${plural(sum.optLong("bills"), "bill")} · GST ${inr(sum.optLong("gst"))}", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                }
                val modes = book?.optJSONArray("by_mode")
                if (modes != null && modes.length() > 0) {
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (i in 0 until modes.length()) {
                            val m = modes.optJSONArray(i) ?: continue
                            Column(Modifier.weight(1f)) { Label(modeName(m.optString(0))); Text(inr(m.optLong(2)), style = MaterialTheme.typography.titleMedium, color = T.text) }
                        }
                    }
                }
                val c = sum.optJSONArray("cancelled")
                if (c != null && c.optLong(0) > 0) Text("Cancelled: ${c.optLong(0)} · ${inr(c.optLong(1))}", Modifier.padding(top = 10.dp), style = MaterialTheme.typography.bodySmall, color = T.danger)
            }
        }
        if (d == null) item { if (err.isNotEmpty()) SCard { Text(err, color = T.danger) } else Loading() }
        if (d != null && rows.isEmpty()) item { Empty(Icons.Rounded.ReceiptLong, "No bills", if (q.isNotEmpty()) "Nothing matches your search." else "No bills in this period.") }
        items(rows, key = { it.optString("no") + it.optBoolean("app") }) { b ->
            val cancelled = b.optString("mode").let { it == "Cancelled" || it == "Deleted" } || b.optBoolean("cancelled")
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(T.card)
                    .clickable(enabled = !off || b.optBoolean("app")) { app.go(Screen.Bill(b.optString("no"))) }.padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(b.optString("no"), style = MaterialTheme.typography.titleMedium, color = T.text)
                    Text(
                        listOf(b.optString("created_at").drop(11).take(5), b.optString("customer"), b.optString("source").replaceFirstChar { it.uppercase() }).filter { it.isNotEmpty() }.joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall, color = T.sub, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                Column(horizontalAlignment = Alignment.End) {
                    Text(inr(b.optLong("total")), style = MaterialTheme.typography.titleMedium, color = if (cancelled) T.sub else T.text)
                    Spacer(Modifier.height(4.dp))
                    val m = b.optString("mode")
                    Badge(if (b.optBoolean("app")) "App · " + b.optString("status") else modeName(m), when { cancelled -> Tone.Danger; m == "Credit" -> Tone.Warning; b.optBoolean("app") -> Tone.Primary; else -> Tone.Success })
                }
            }
        }
    }
}

@Composable
fun BillScreen(app: AppState, no: String) {
    var b by remember { mutableStateOf<JSONObject?>(null) }
    LaunchedEffect(no) {
        try { b = app.api.call("bill/${app.api.q(no).replace("+", "%20")}") } catch (e: Exception) { app.fail(e); app.back() }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { app.back() }
            Spacer(Modifier.width(12.dp))
            Column {
                Label(b?.optString("created_at")?.let { whenText(it) } ?: (b?.optString("at")?.let { whenText(it) } ?: "Bill"))
                Text(no, style = MaterialTheme.typography.titleLarge, color = T.text)
            }
        }
        val x = b ?: run { Loading(); return@Column }
        LazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            item {
                SCard {
                    Label("Total")
                    Text(inr(x.optLong("total")), style = MaterialTheme.typography.displayLarge, color = if (x.optBoolean("cancelled")) T.sub else T.text)
                    Spacer(Modifier.height(6.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (x.optBoolean("cancelled")) Badge("Cancelled", Tone.Danger)
                        val pays = x.optJSONArray("payments")
                        if (pays != null && pays.length() > 1) for (i in 0 until pays.length()) pays.optJSONArray(i)?.let { Badge("${modeName(it.optString(0))} ${inr(it.optLong(1))}", Tone.Success) }
                        else Badge(modeName(x.optString("mode")), if (x.optString("mode") == "Credit") Tone.Warning else Tone.Success)
                        x.optString("status").takeIf { it.isNotEmpty() }?.let { Badge(it.replaceFirstChar { c -> c.uppercase() }, Tone.Primary) }
                    }
                    listOf(x.optString("place"), x.optString("customer"), x.optString("phone"), x.optString("user").let { if (it.isEmpty()) "" else "by $it" })
                        .filter { it.isNotEmpty() }.joinToString(" · ").takeIf { it.isNotEmpty() }
                        ?.let { Text(it, Modifier.padding(top = 10.dp), style = MaterialTheme.typography.bodySmall, color = T.sub) }
                }
            }
            item {
                SCard {
                    x.optJSONArray("lines").objects().forEach { l ->
                        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                            Text("${l.optInt("qty")} × ", style = MaterialTheme.typography.bodyMedium, color = T.sub)
                            Text(l.optString("name"), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = T.text)
                            Text(inr(if (l.has("amount")) l.optLong("amount") else l.optLong("qty") * l.optLong("price")), style = MaterialTheme.typography.bodyMedium, color = T.text)
                        }
                    }
                    Divider()
                    KV("Items", inr(x.optLong("subtotal")))
                    if (x.optLong("discount") > 0) KV("Discount", "−" + inr(x.optLong("discount")), color = T.success)
                    KV("GST", inr(x.optLong("gst")))
                    if (x.optLong("round_off") != 0L) KV("Round off", inr(x.optLong("round_off")))
                    KV("Total", inr(x.optLong("total")), bold = true)
                }
            }
        }
    }
}
