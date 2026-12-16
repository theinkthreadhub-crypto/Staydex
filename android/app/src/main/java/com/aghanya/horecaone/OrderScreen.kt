package com.aghanya.horecaone

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CurrencyRupee
import androidx.compose.material.icons.rounded.Print
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Restaurant
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

data class Opt(val id: Long, val kind: String, val name: String, val base: Long, val price: Long)
data class Item(val id: Long, val name: String, val cat: String, val veg: Boolean, val off: Boolean, val price: Long, val base: Long, val opts: List<Opt>, val combo: String, val gst: Int = 0) {
    val sizes get() = opts.filter { it.kind == "size" }
    val addons get() = opts.filter { it.kind == "addon" }
    val fromPrice get() = sizes.minOfOrNull { it.price } ?: price
}

fun parseMenu(o: JSONObject): List<Item> = o.optJSONArray("items").objects().map { i ->
    Item(
        i.optLong("id"), i.optString("name"), i.optString("cat"), i.optBoolean("veg", true), i.optBoolean("off"), i.optLong("price"), i.optLong("base"),
        i.optJSONArray("opts").objects().map { Opt(it.optLong("id"), it.optString("kind"), it.optString("name"), it.optLong("base"), it.optLong("price")) },
        if (i.isNull("combo")) "" else i.optString("combo"),
        i.optInt("gst"),
    )
}

/** A cart line: item + chosen size / add-ons (sorted ids). */
data class Key(val item: Long, val opts: List<Long>)

/** Price before GST of a cart line (how the PC and the cloud bill it). */
fun baseOf(menu: List<Item>, k: Key): Long {
    val i = menu.firstOrNull { it.id == k.item } ?: return 0
    val os = i.opts.filter { it.id in k.opts }
    val s = os.firstOrNull { it.kind == "size" }
    return (s?.base ?: i.base) + os.filter { it.kind == "addon" }.sumOf { it.base }
}

fun lineOf(menu: List<Item>, k: Key): Triple<String, Long, Item?> {
    val i = menu.firstOrNull { it.id == k.item } ?: return Triple("?", 0, null)
    val os = i.opts.filter { it.id in k.opts }
    val s = os.firstOrNull { it.kind == "size" }
    val ad = os.filter { it.kind == "addon" }
    var name = if (s != null) "${i.name} (${s.name})" else i.name
    if (ad.isNotEmpty()) name += " + " + ad.joinToString(", ") { it.name }
    return Triple(name, (s?.price ?: i.price) + ad.sumOf { it.price }, i)
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun OrderScreen(app: AppState, table: Long, name: String) {
    val me = app.me ?: return
    val scope = rememberCoroutineScope()
    var menu by remember { mutableStateOf(app.menuCache) }
    var order by remember { mutableStateOf<JSONObject?>(null) }
    var loaded by remember { mutableStateOf(false) }
    val cart = remember { mutableStateMapOf<Key, Int>() }
    var view by remember { mutableStateOf("Menu") }
    var q by remember { mutableStateOf("") }
    var cat by remember { mutableStateOf("All") }
    var picking by remember { mutableStateOf<Item?>(null) }
    var sending by remember { mutableStateOf(false) }
    var guests by remember { mutableStateOf(2) }

    suspend fun loadOrder() {
        try { order = app.api.call("order/$table").optJSONObject("order"); loaded = true } catch (e: Exception) { app.fail(e) }
    }
    LaunchedEffect(Unit) {
        if (menu.isEmpty()) try { menu = parseMenu(app.api.call("menu")); app.menuCache = menu } catch (e: Exception) { app.fail(e) }
        else scope.launch { runCatching { menu = parseMenu(app.api.call("menu")); app.menuCache = menu } }
        loadOrder()
        if (order != null) view = "Order"
    }
    val lines = order?.optJSONArray("lines").objects()
    val running = lines.sumOf { it.optLong("qty") * it.optLong("price") }
    val cartCount = cart.values.sum()
    val cartAmt = cart.entries.sumOf { (k, n) -> lineOf(menu, k).second * n }
    val cats = listOf("All") + menu.map { it.cat }.filter { it.isNotEmpty() }.distinct()
    val shown = menu.filter { (cat == "All" || it.cat == cat) && (q.isBlank() || it.name.contains(q.trim(), true) || it.cat.contains(q.trim(), true)) }

    fun add(i: Item) {
        if (i.off) return
        if (i.opts.isNotEmpty()) { picking = i; return }
        val k = Key(i.id, emptyList()); cart[k] = ((cart[k] ?: 0) + 1).coerceAtMost(99)
    }
    fun countOf(i: Item) = cart.entries.filter { it.key.item == i.id }.sumOf { it.value }
    fun minus(i: Item) {
        val k = cart.keys.lastOrNull { it.item == i.id } ?: return
        val n = (cart[k] ?: 0) - 1
        if (n <= 0) cart.remove(k) else cart[k] = n
    }

    Box(Modifier.fillMaxSize().statusBarsPadding()) {
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { app.back() }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(name, style = MaterialTheme.typography.headlineLarge, color = T.text, maxLines = 1)
                    Text(if (order == null) (if (loaded) "Free table" else "") else "${plural(order?.optLong("guests") ?: 0, "guest")} · running ${inr(running)} + GST", style = MaterialTheme.typography.bodySmall, color = T.sub)
                }
            }
            Segmented(listOf("Menu" to "Menu", "Order" to "Order" + if (lines.isNotEmpty()) " (${lines.sumOf { it.optInt("qty") }})" else ""), view, Modifier.padding(horizontal = 16.dp)) { view = it }
            Spacer(Modifier.height(10.dp))
            if (view == "Menu") {
                Field(q, { q = it }, "Search dishes", Modifier.padding(horizontal = 16.dp), leading = Icons.Rounded.Search)
                Spacer(Modifier.height(10.dp))
                LazyRow(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(cats) { c -> Chip(c, c == cat) { cat = c } }
                }
                Spacer(Modifier.height(8.dp))
                if (menu.isEmpty()) Loading()
                LazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 16.dp, end = 16.dp, bottom = 140.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(shown, key = { it.id }) { i ->
                        val n = countOf(i)
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(T.card).alpha(if (i.off) 0.5f else 1f).clickable(enabled = !i.off) { add(i) }.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            VegDot(i.veg)
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(i.name, style = MaterialTheme.typography.bodyLarge, color = T.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(
                                    if (i.off) "Sold out" else (if (i.sizes.isNotEmpty()) "from " else "") + inr(i.fromPrice) + (if (i.combo.isNotEmpty()) " · ${i.combo}" else ""),
                                    style = MaterialTheme.typography.bodySmall, color = if (i.off) T.danger else T.sub, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (!i.off) Stepper(n, onMinus = { minus(i) }, onPlus = { add(i) })
                        }
                    }
                }
            } else {
                LazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 16.dp, end = 16.dp, bottom = 140.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (order == null && cart.isEmpty()) item { Empty(Icons.Rounded.Restaurant, "No order yet", "Add dishes from the menu, then send the KOT.") }
                    if (order == null && cart.isNotEmpty()) item {
                        SCard {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("Guests", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                                Stepper(guests, onMinus = { guests = (guests - 1).coerceAtLeast(1) }, onPlus = { guests = (guests + 1).coerceAtMost(50) }, always = true)
                            }
                        }
                    }
                    if (cart.isNotEmpty()) item {
                        SCard {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("New · not sent", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                                Badge("$cartCount items", Tone.Warning)
                            }
                            cart.entries.sortedBy { it.key.item }.forEach { (k, n) ->
                                val (nm, price) = lineOf(menu, k)
                                Row(Modifier.fillMaxWidth().padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                    Column(Modifier.weight(1f)) {
                                        Text(nm, style = MaterialTheme.typography.bodyLarge, color = T.text)
                                        Text(inr(price * n), style = MaterialTheme.typography.bodySmall, color = T.sub)
                                    }
                                    Stepper(n, onMinus = { if (n <= 1) cart.remove(k) else cart[k] = n - 1 }, onPlus = { cart[k] = (n + 1).coerceAtMost(99) })
                                }
                            }
                        }
                    }
                    if (lines.isNotEmpty()) item {
                        SCard {
                            Text("In the kitchen", style = MaterialTheme.typography.titleMedium, color = T.text)
                            lines.forEach { l ->
                                val sent = !l.isNull("kot_no")
                                Row(Modifier.fillMaxWidth().padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                    Column(Modifier.weight(1f)) {
                                        Text(l.optString("name"), style = MaterialTheme.typography.bodyLarge, color = T.text)
                                        Text(
                                            (if (sent) "KOT #${l.optLong("kot_no")}" else "Not sent") + " · " + inr(l.optLong("qty") * l.optLong("price")) + (if (l.optString("source") == "qr") " · QR" else ""),
                                            style = MaterialTheme.typography.bodySmall, color = if (sent) T.sub else T.warning,
                                        )
                                    }
                                    if (sent) {
                                        Text("× ${l.optInt("qty")}", style = MaterialTheme.typography.titleMedium, color = T.text)
                                        if (me.can("kot_cancel")) {
                                            Spacer(Modifier.width(8.dp))
                                            Box(Modifier.size(38.dp).clip(CircleShape).background(T.danger.copy(alpha = 0.1f)).clickable {
                                                scope.launch {
                                                    try { app.api.call("line/${l.optLong("id")}", JSONObject().put("qty", l.optInt("qty") - 1)); loadOrder(); app.ok("One ${l.optString("name")} cancelled") } catch (e: Exception) { app.fail(e) }
                                                }
                                            }, contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Remove, "Cancel one", tint = T.danger, modifier = Modifier.size(20.dp)) }
                                        }
                                    } else Stepper(l.optInt("qty"), onMinus = {
                                        scope.launch {
                                            try { app.api.call("line/${l.optLong("id")}", JSONObject().put("qty", l.optInt("qty") - 1)); loadOrder(); app.ok(if (sent) "Item cancelled: the kitchen gets a note" else "Updated") } catch (e: Exception) { app.fail(e) }
                                        }
                                    }, onPlus = {
                                        scope.launch {
                                            try { app.api.call("line/${l.optLong("id")}", JSONObject().put("qty", l.optInt("qty") + 1)); loadOrder() } catch (e: Exception) { app.fail(e) }
                                        }
                                    })
                                }
                            }
                            Divider()
                            KV("Running (before GST)", inr(running), bold = true)
                        }
                    }
                    if (order != null && cart.isEmpty()) item {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            PillButton("Print bill", Modifier.weight(1f), kind = Btn.Secondary, icon = Icons.Rounded.Print) {
                                scope.launch { try { app.api.call("order/$table/print", JSONObject()); app.ok("Bill printed at the counter") } catch (e: Exception) { app.fail(e) } }
                            }
                            if (me.can("billing")) PillButton("Settle", Modifier.weight(1f), icon = Icons.Rounded.CurrencyRupee) { app.go(Screen.Settle(table, name)) }
                        }
                    }
                }
            }
        }

        // send bar
        AnimatedVisibility(cart.isNotEmpty(), Modifier.align(Alignment.BottomCenter), enter = slideInVertically { it }, exit = slideOutVertically { it }) {
            Row(
                Modifier.navigationBarsPadding().padding(16.dp).fillMaxWidth().height(64.dp).shadow(14.dp, Pill).clip(Pill).background(T.accent)
                    .clickable(enabled = !sending) {
                        scope.launch {
                            sending = true
                            try {
                                val arr = JSONArray()
                                cart.forEach { (k, n) -> arr.put(JSONObject().put("item_id", k.item).put("qty", n).put("opts", JSONArray(k.opts))) }
                                val r = app.api.call("order/$table/kot", JSONObject().put("guests", if (order == null) guests else order!!.optInt("guests")).put("lines", arr))
                                cart.clear()
                                app.ok(if (r.optBoolean("printed")) "KOT #${r.optLong("kot")} sent to the kitchen" else "KOT #${r.optLong("kot")} saved" + (r.optString("print_error").takeIf { it.isNotEmpty() }?.let { ": $it" } ?: ""))
                                loadOrder(); view = "Order"; app.tick++
                            } catch (e: Exception) { app.fail(e) }
                            sending = false
                        }
                    }
                    .padding(horizontal = 22.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(32.dp).clip(CircleShape).background(T.onAccent.copy(alpha = 0.2f)), contentAlignment = Alignment.Center) {
                    Text("$cartCount", style = MaterialTheme.typography.labelLarge, color = T.onAccent)
                }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(if (sending) "Sending…" else "Send KOT", style = MaterialTheme.typography.labelLarge, color = T.onAccent)
                    Text(inr(cartAmt), style = MaterialTheme.typography.bodySmall, color = T.onAccent.copy(alpha = 0.85f))
                }
                Icon(Icons.Rounded.Send, null, tint = T.onAccent)
            }
        }
    }

    picking?.let { i -> OptionSheet(i, menu, onClose = { picking = null }) { k -> cart[k] = ((cart[k] ?: 0) + 1).coerceAtMost(99) } }
}

/** Bottom sheet: choose the size and add-ons of a dish. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun OptionSheet(i: Item, menu: List<Item>, onClose: () -> Unit, onAdd: (Key) -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var size by remember(i.id) { mutableStateOf(i.sizes.firstOrNull()?.id ?: 0L) }
    val sel = remember(i.id) { mutableStateMapOf<Long, Boolean>() }
    ModalBottomSheet(onDismissRequest = onClose, sheetState = sheet, containerColor = T.card) {
        Column(Modifier.padding(horizontal = 20.dp).padding(bottom = 28.dp).imePadding(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(i.name, style = MaterialTheme.typography.titleLarge, color = T.text)
            if (i.combo.isNotEmpty()) Text("Includes ${i.combo}", style = MaterialTheme.typography.bodySmall, color = T.sub)
            if (i.sizes.isNotEmpty()) {
                Label("Size")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    i.sizes.forEach { o -> OptChip("${o.name} ${inr(o.price)}", o.id == size) { size = o.id } }
                }
            }
            if (i.addons.isNotEmpty()) {
                Label("Add-ons")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    i.addons.forEach { o -> OptChip("${o.name} + ${inr(o.price)}", sel[o.id] == true) { sel[o.id] = sel[o.id] != true } }
                }
            }
            val ids = (listOfNotNull(size.takeIf { it > 0 }) + sel.filterValues { it }.keys).sorted()
            PillButton("Add · ${inr(lineOf(menu, Key(i.id, ids)).second)}", Modifier.fillMaxWidth()) { onAdd(Key(i.id, ids)); onClose() }
        }
    }
}

@Composable
private fun OptChip(text: String, on: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.height(40.dp).clip(Pill).background(if (on) T.accent else T.muted).clickable { onClick() }.padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = MaterialTheme.typography.labelMedium, color = if (on) T.onAccent else T.text) }
}

@Composable
fun Stepper(n: Int, onMinus: () -> Unit, onPlus: () -> Unit, always: Boolean = false) {
    if (n == 0 && !always) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(T.accent.copy(alpha = 0.12f)).clickable { onPlus() }, contentAlignment = Alignment.Center) {
            Icon(Icons.Rounded.Add, "Add", tint = T.accent)
        }
        return
    }
    Row(Modifier.clip(Pill).background(T.muted), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(38.dp).clip(CircleShape).clickable { onMinus() }, contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Remove, "Less", tint = T.accent, modifier = Modifier.size(20.dp)) }
        Text("$n", Modifier.width(26.dp), style = MaterialTheme.typography.titleMedium, color = T.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Box(Modifier.size(38.dp).clip(CircleShape).clickable { onPlus() }, contentAlignment = Alignment.Center) { Icon(Icons.Rounded.Add, "More", tint = T.accent, modifier = Modifier.size(20.dp)) }
    }
}
