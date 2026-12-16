package com.aghanya.horecaone

import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/** Totals exactly as the PC and the cloud make them: discount before GST, total rounded to the rupee (paise). */
data class Totals(val subtotal: Long, val discount: Long, val gst: Long, val roundOff: Long, val total: Long)

fun totalsOf(lines: List<Triple<Long, Int, Int>>, discount: Long): Totals { // (price before GST, qty, GST %)
    val sub = lines.sumOf { it.first * it.second }
    val d = discount.coerceIn(0, sub)
    val factor = if (sub > 0) (sub - d).toDouble() / sub else 0.0
    val gst = Math.round(lines.sumOf { it.first * it.second * it.third / 100.0 } * factor)
    val raw = sub - d + gst
    val total = Math.round(raw / 100.0) * 100
    return Totals(sub, d, gst, total - raw, total)
}

/**
 * Billing while the shop PC is off (owner / manager): menu from the PC's last copy, the bill is made in the cloud
 * (APP/26-27/… series) and goes into the PC's books the moment the PC is on. No printing: share on WhatsApp.
 */
@Composable
fun NewBillScreen(app: AppState) {
    val me = app.me ?: return
    val scope = rememberCoroutineScope()
    val ctx = LocalContext.current
    var menu by remember { mutableStateOf<List<Item>>(emptyList()) }
    var loaded by remember { mutableStateOf(false) }
    val cart = remember { mutableStateMapOf<Key, Int>() }
    var q by remember { mutableStateOf("") }
    var cat by remember { mutableStateOf("All") }
    var picking by remember { mutableStateOf<Item?>(null) }
    var step by remember { mutableStateOf(0) }              // 0 items, 1 pay, 2 done
    var mode by remember { mutableStateOf("Cash") }
    var disc by remember { mutableStateOf("") }
    var customer by remember { mutableStateOf("") }
    var phone by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf<JSONObject?>(null) }
    var cid by remember { mutableStateOf(UUID.randomUUID().toString()) }

    LaunchedEffect(Unit) {
        try { menu = parseMenu(app.api.call("menu")) } catch (e: Exception) { app.fail(e) }
        loaded = true
    }
    val count = cart.values.sum()
    val discount = ((disc.toDoubleOrNull() ?: 0.0) * 100).toLong()
    val t = totalsOf(cart.entries.map { (k, n) -> Triple(baseOf(menu, k), n, menu.firstOrNull { it.id == k.item }?.gst ?: 0) }, discount)
    fun add(i: Item) {
        if (i.off) return
        if (i.opts.isNotEmpty()) { picking = i; return }
        val k = Key(i.id, emptyList()); cart[k] = ((cart[k] ?: 0) + 1).coerceAtMost(99)
    }
    fun reset() { cart.clear(); disc = ""; customer = ""; phone = ""; mode = "Cash"; done = null; step = 0; cid = UUID.randomUUID().toString() }

    if (step == 2 && done != null) {
        val b = done!!
        Column(Modifier.fillMaxSize().padding(horizontal = 20.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Spacer(Modifier.height(40.dp))
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { IconTile(Icons.Rounded.CheckCircle, Tile.green, 72.dp) }
            Text("Bill saved", Modifier.fillMaxWidth(), style = MaterialTheme.typography.headlineLarge, color = T.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            Text("${b.optString("no")} · ${inr(b.optLong("total"))} · ${modeName(b.optString("mode"))}", Modifier.fillMaxWidth(), style = MaterialTheme.typography.bodyLarge, color = T.sub, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            SCard {
                Text("It goes into the shop PC's books by itself when the PC is on.", style = MaterialTheme.typography.bodyMedium, color = T.sub)
            }
            PillButton("Send on WhatsApp", Modifier.fillMaxWidth(), kind = Btn.Success, icon = Icons.Rounded.Share) {
                val text = buildString {
                    append("*${me.shop}*\nBill ${b.optString("no")}\n\n")
                    b.optJSONArray("lines").objects().forEach { l -> append("${l.optInt("qty")} × ${l.optString("name")}  ${inr(l.optLong("price") * l.optInt("qty"))}\n") }
                    if (b.optLong("discount") > 0) append("\nDiscount −${inr(b.optLong("discount"))}")
                    append("\nGST ${inr(b.optLong("gst"))}\n*Total ${inr(b.optLong("total"))}*\nPaid by ${modeName(b.optString("mode"))}\n\nThank you!")
                }
                val p = b.optString("phone")
                val uri = Uri.parse("https://wa.me/" + (if (p.length == 10) "91$p" else "") + "?text=" + Uri.encode(text))
                runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, uri)) }.onFailure { app.fail(ApiError(0, "WhatsApp is not installed")) }
            }
            PillButton("New bill", Modifier.fillMaxWidth()) { reset() }
        }
        return
    }

    Box(Modifier.fillMaxSize()) {
        if (step == 0) Column(Modifier.fillMaxSize()) {
            Spacer(Modifier.height(4.dp))
            Header("New bill", "Shop PC is off · bill from the phone")
            Row(Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(T.warning.copy(alpha = 0.1f)).padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.CloudOff, null, tint = T.warning, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(10.dp))
                Text("Prices from the shop PC's last update. No printing: send the bill on WhatsApp.", style = MaterialTheme.typography.bodySmall, color = T.warning)
            }
            Spacer(Modifier.height(10.dp))
            Field(q, { q = it }, "Search dishes", Modifier.padding(horizontal = 16.dp), leading = Icons.Rounded.Search)
            Spacer(Modifier.height(10.dp))
            val cats = listOf("All") + menu.map { it.cat }.filter { it.isNotEmpty() }.distinct()
            LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(cats) { c -> Chip(c, c == cat) { cat = c } } }
            Spacer(Modifier.height(8.dp))
            if (!loaded) Loading()
            if (loaded && menu.isEmpty()) Empty(Icons.Rounded.CloudOff, "No menu yet", "Turn the shop PC on once with Cloud sync on; then the menu is here even when the PC is off.")
            val shown = menu.filter { (cat == "All" || it.cat == cat) && (q.isBlank() || it.name.contains(q.trim(), true)) }
            LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 220.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(shown, key = { it.id }) { i ->
                    val n = cart.entries.filter { it.key.item == i.id }.sumOf { it.value }
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(T.card).alpha(if (i.off) 0.5f else 1f).clickable(enabled = !i.off) { add(i) }.padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        VegDot(i.veg)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(i.name, style = MaterialTheme.typography.bodyLarge, color = T.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(if (i.off) "Sold out" else (if (i.sizes.isNotEmpty()) "from " else "") + inr(i.fromPrice), style = MaterialTheme.typography.bodySmall, color = if (i.off) T.danger else T.sub)
                        }
                        if (!i.off) Stepper(n, onMinus = {
                            val k = cart.keys.lastOrNull { it.item == i.id }
                            if (k != null) { val m = (cart[k] ?: 0) - 1; if (m <= 0) cart.remove(k) else cart[k] = m }
                        }, onPlus = { add(i) })
                    }
                }
            }
        } else Column(Modifier.fillMaxSize().imePadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { step = 0 }
                Spacer(Modifier.width(12.dp))
                Column { Label("New bill"); Text("Payment", style = MaterialTheme.typography.headlineLarge, color = T.text) }
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 200.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                SCard {
                    Label("To pay")
                    Text(inr(t.total), style = MaterialTheme.typography.displayLarge, color = T.text)
                    Spacer(Modifier.height(6.dp))
                    cart.entries.sortedBy { it.key.item }.forEach { (k, n) ->
                        val (nm, price) = lineOf(menu, k)
                        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(nm, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = T.text)
                            Stepper(n, onMinus = { if (n <= 1) cart.remove(k) else cart[k] = n - 1 }, onPlus = { cart[k] = (n + 1).coerceAtMost(99) })
                            Spacer(Modifier.width(8.dp))
                            Text(inr(price * n), Modifier.width(78.dp), style = MaterialTheme.typography.bodyMedium, color = T.text, textAlign = androidx.compose.ui.text.style.TextAlign.End)
                        }
                    }
                    Divider()
                    KV("Items", inr(t.subtotal))
                    if (t.discount > 0) KV("Discount", "−" + inr(t.discount), color = T.success)
                    KV("GST", inr(t.gst))
                    if (t.roundOff != 0L) KV("Round off", inr(t.roundOff))
                }
                SCard {
                    Label("Paid by")
                    Spacer(Modifier.height(10.dp))
                    Segmented(buildList { add("Cash"); add("UPI"); add("Card"); if (me.can("due")) add("Credit") }.map { it to modeName(it) }, mode) { mode = it }
                    if (me.can("discount")) {
                        Spacer(Modifier.height(14.dp)); Label("Discount (₹)"); Spacer(Modifier.height(6.dp))
                        Field(disc, { v -> disc = v.filter { it.isDigit() || it == '.' }.take(8) }, "0", keyboard = KeyboardType.Decimal)
                    }
                }
                SCard {
                    Label(if (mode == "Credit") "Customer (needed for Due)" else "Customer (optional)")
                    Spacer(Modifier.height(8.dp))
                    Field(customer, { customer = it.take(60) }, "Name", leading = Icons.Rounded.Person)
                    Spacer(Modifier.height(8.dp))
                    Field(phone, { v -> phone = v.filter { it.isDigit() }.takeLast(10) }, "Mobile number", keyboard = KeyboardType.Phone, leading = Icons.Rounded.Phone)
                }
            }
        }

        AnimatedVisibility(count > 0, Modifier.align(Alignment.BottomCenter), enter = slideInVertically { it }, exit = slideOutVertically { it }) {
            Row(
                Modifier.navigationBarsPadding().padding(start = 16.dp, end = 16.dp, bottom = 92.dp).fillMaxWidth().height(64.dp)
                    .shadow(14.dp, Pill).clip(Pill).background(if (step == 0) T.accent else T.success)
                    .clickable(enabled = !busy && (step == 0 || mode != "Credit" || (customer.isNotBlank() && phone.length == 10))) {
                        if (step == 0) { step = 1; return@clickable }
                        scope.launch {
                            busy = true
                            try {
                                val arr = JSONArray()
                                cart.forEach { (k, n) -> arr.put(JSONObject().put("item_id", k.item).put("qty", n).put("opts", JSONArray(k.opts))) }
                                val r = app.api.call("bill", JSONObject().put("cid", cid).put("lines", arr).put("mode", mode).put("discount", discount).put("customer", customer).put("phone", phone))
                                done = r; step = 2; app.tick++
                                app.ok("Bill ${r.optString("no")} saved")
                            } catch (e: Exception) { app.fail(e) }
                            busy = false
                        }
                    }
                    .padding(horizontal = 22.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(32.dp).clip(CircleShape).background(T.onAccent.copy(alpha = 0.2f)), contentAlignment = Alignment.Center) {
                    Text("$count", style = MaterialTheme.typography.labelLarge, color = T.onAccent)
                }
                Spacer(Modifier.width(12.dp))
                Text(
                    if (step == 0) "Next · ${inr(t.total)}" else if (busy) "Saving…" else "Save bill · ${inr(t.total)}",
                    Modifier.weight(1f), style = MaterialTheme.typography.labelLarge, color = T.onAccent,
                )
                Icon(if (step == 0) Icons.AutoMirrored.Rounded.ArrowForward else Icons.Rounded.CheckCircle, null, tint = T.onAccent)
            }
        }
    }
    picking?.let { i -> OptionSheet(i, menu, onClose = { picking = null }) { k -> cart[k] = ((cart[k] ?: 0) + 1).coerceAtMost(99) } }
}
