package com.aghanya.horecaone

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForwardIos
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.Call
import androidx.compose.material.icons.rounded.MenuBook
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

@Composable
fun MoreScreen(app: AppState) {
    val me = app.me ?: return
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var menuOpen by remember { mutableStateOf(false) }
    if (menuOpen) { MenuAdmin(app) { menuOpen = false }; return }
    val version = runCatching { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }.getOrNull() ?: ""

    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        item { Header("More") }
        item {
            SCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconTile(Icons.Rounded.Person, Tile.blue, 52.dp)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text(me.name, style = MaterialTheme.typography.titleLarge, color = T.text)
                        Text("${me.role.replaceFirstChar { it.uppercase() }} · ${me.shop}", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                    ConnPill(app.api.route)
                }
            }
        }
        item {
            SCard(padding = 6.dp) {
                if (me.can("menu") && app.api.route != Route.OFF) Row1(Icons.Rounded.MenuBook, Tile.orange, "Menu", "Sold out and prices") { menuOpen = true }
                Row1(Icons.Rounded.Storefront, Tile.green, "Shop connection", when (app.api.route) {
                    Route.LAN -> "Wi-Fi · ${app.store.lan}"; Route.CLOUD -> "Internet · ${app.store.hotel}"; Route.OFF -> "Shop PC is off · ${app.store.hotel}"
                }) { app.go(Screen.Connect) }
                Row1(Icons.Rounded.Call, Tile.teal, "Help", HELP) { runCatching { ctx.startActivity(Intent(Intent.ACTION_DIAL, Uri.parse("tel:${HELP.replace(" ", "")}"))) } }
                Row1(Icons.AutoMirrored.Rounded.Logout, Tile.pink, "Sign out", "") {
                    scope.launch { runCatching { if (app.api.route != Route.OFF) app.api.call("logout", JSONObject()) }; app.signOut(); app.ok("Signed out") }
                }
            }
        }
        item { Text("HoReCa One app $version · Help $HELP", Modifier.fillMaxWidth().padding(8.dp), style = MaterialTheme.typography.bodySmall, color = T.sub, textAlign = androidx.compose.ui.text.style.TextAlign.Center) }
    }
}

@Composable
private fun Row1(icon: ImageVector, color: Color, title: String, sub: String, onClick: () -> Unit) {
    SCard(onClick = onClick, padding = 12.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconTile(icon, color)
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = T.text)
                if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.bodySmall, color = T.sub)
            }
            Icon(Icons.AutoMirrored.Rounded.ArrowForwardIos, null, tint = T.sub, modifier = Modifier.width(14.dp))
        }
    }
}

/** Owner / manager: mark dishes sold out (they disappear from the guest QR menu and the phones). */
@Composable
private fun MenuAdmin(app: AppState, close: () -> Unit) {
    val scope = rememberCoroutineScope()
    var items by remember { mutableStateOf(app.menuCache) }
    var q by remember { mutableStateOf("") }
    androidx.activity.compose.BackHandler { close() }
    LaunchedEffect(Unit) { try { items = parseMenu(app.api.call("menu")); app.menuCache = items } catch (e: Exception) { app.fail(e) } }
    val shown = items.filter { q.isBlank() || it.name.contains(q.trim(), true) || it.cat.contains(q.trim(), true) }
    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            Header("Menu", "${items.count { it.off }} sold out") { PillButton("Done", kind = Btn.Secondary, height = 40.dp) { close() } }
        }
        item { Field(q, { q = it }, "Search dishes", leading = Icons.Rounded.Search) }
        if (items.isEmpty()) item { Loading() }
        items(shown, key = { it.id }) { i ->
            SCard(padding = 14.dp) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    VegDot(i.veg)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(i.name, style = MaterialTheme.typography.bodyLarge, color = T.text)
                        Text("${i.cat} · ${inr(i.price)}", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                    Switch(!i.off, { on ->
                        scope.launch {
                            try {
                                app.api.call("item/${i.id}", JSONObject().put("off", !on))
                                items = items.map { if (it.id == i.id) it.copy(off = !on) else it }; app.menuCache = items
                                app.ok(if (on) "${i.name} is available" else "${i.name} is sold out")
                            } catch (e: Exception) { app.fail(e) }
                        }
                    }, colors = SwitchDefaults.colors(checkedTrackColor = T.success, checkedThumbColor = Color.White))
                }
            }
        }
        item { Spacer(Modifier.height(20.dp)) }
    }
}
