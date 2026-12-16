package com.aghanya.horecaone

import androidx.compose.animation.AnimatedVisibility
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.automirrored.rounded.Backspace
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import org.json.JSONObject

@Composable
private fun Brand(sub: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth().padding(top = 36.dp, bottom = 24.dp)) {
        androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(R.drawable.ic_logo), "HoReCa One", Modifier.size(76.dp))
        Spacer(Modifier.height(16.dp))
        Text("HoReCa One", style = MaterialTheme.typography.headlineLarge, color = T.text)
        Spacer(Modifier.height(4.dp))
        Text(sub, style = MaterialTheme.typography.bodyMedium, color = T.sub, textAlign = TextAlign.Center)
    }
}

/** First screen: find the shop. On the shop Wi-Fi the app finds the PC by itself; anywhere else the mobile number finds the shop. */
@Composable
fun ConnectScreen(app: AppState) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var phone by remember { mutableStateOf(app.store.phone) }
    var busy by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var msg by remember { mutableStateOf("") }
    val found = remember { mutableStateListOf<Found>() }
    var hotels by remember { mutableStateOf<List<Hotel>>(emptyList()) }
    var manual by remember { mutableStateOf(false) }
    var addr by remember { mutableStateOf("") }

    fun useLan(f: Found) {
        app.store.lan = f.addr
        if (f.hotel.isNotEmpty()) { app.store.hotel = f.hotel; if (f.cloud.isNotEmpty()) app.store.cloud = f.cloud }
        app.api.route = Route.LAN
        app.reset(if (app.me != null && app.store.token.isNotEmpty()) Screen.Main else Screen.Login)
    }
    fun useCloud(h: Hotel) {
        if (h.code != app.store.hotel) app.store.signOut()
        app.store.hotel = h.code; app.store.cloud = CLOUD_URL; app.store.phone = phone
        app.api.route = Route.CLOUD
        app.reset(Screen.Login)
    }
    suspend fun scan() {
        scanning = true; found.clear()
        Discover.scan(ctx, app.store.lan) { f -> found.add(f) }
        scanning = false
        if (found.size == 1 && app.store.lan.isEmpty()) useLan(found[0])
    }
    LaunchedEffect(Unit) { scan() }

    Column(
        Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (app.stack.size > 1) RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { app.back() }
        Brand("One app for the owner and the staff")

        SCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconTile(Icons.Rounded.Cloud, Tile.indigo)
                Spacer(Modifier.width(12.dp))
                Column {
                    Text("Sign in with your mobile number", style = MaterialTheme.typography.titleMedium, color = T.text)
                    Text("Works anywhere: Wi-Fi or mobile data", style = MaterialTheme.typography.bodySmall, color = T.sub)
                }
            }
            Spacer(Modifier.height(14.dp))
            Field(phone, { v -> phone = v.filter { it.isDigit() }.takeLast(10); msg = "" }, "Mobile number", keyboard = KeyboardType.Phone, big = true, leading = Icons.Rounded.Phone)
            Spacer(Modifier.height(12.dp))
            PillButton("Continue", Modifier.fillMaxWidth(), icon = Icons.AutoMirrored.Rounded.ArrowForward, busy = busy, enabled = phone.length == 10) {
                scope.launch {
                    busy = true; msg = ""; hotels = emptyList()
                    try {
                        val list = Discover.byPhone(CLOUD_URL, phone)
                        when (list.size) {
                            0 -> msg = "No shop has this number. Ask the owner to add your number on the PC (Settings → Users) with Cloud sync on."
                            1 -> useCloud(list[0])
                            else -> hotels = list
                        }
                    } catch (e: Exception) { msg = e.message ?: "Please try again" }
                    busy = false
                }
            }
            if (msg.isNotEmpty()) { Spacer(Modifier.height(10.dp)); Text(msg, color = T.danger, style = MaterialTheme.typography.bodySmall) }
            hotels.forEach { h ->
                Spacer(Modifier.height(10.dp))
                ShopRow(h.name, h.code) { useCloud(h) }
            }
        }

        SCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconTile(Icons.Rounded.Wifi, Tile.green)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text("On the shop Wi-Fi", style = MaterialTheme.typography.titleMedium, color = T.text)
                    Text(if (scanning) "Looking for the shop PC…" else if (found.isEmpty()) "Not found on this Wi-Fi" else "Tap your shop", style = MaterialTheme.typography.bodySmall, color = T.sub)
                }
                PillButton(if (scanning) "…" else "Search", kind = Btn.Secondary, height = 40.dp, enabled = !scanning) { scope.launch { scan() } }
            }
            found.forEach { f ->
                Spacer(Modifier.height(10.dp))
                ShopRow(f.shop.ifEmpty { "HoReCa One" }, f.addr) { useLan(f) }
            }
            Spacer(Modifier.height(8.dp))
            Text("Type the PC address", Modifier.clickable { manual = !manual }.padding(vertical = 6.dp), color = T.accent, style = MaterialTheme.typography.labelMedium)
            AnimatedVisibility(manual) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Field(addr, { addr = it.trim() }, "192.168.1.5", keyboard = KeyboardType.Uri)
                    PillButton("Connect", Modifier.fillMaxWidth(), kind = Btn.Secondary) {
                        scope.launch {
                            val a = addr.removePrefix("http://").substringBefore('/').let { if (':' in it) it else "$it:8787" }
                            val f = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Discover.ping(a, 2500) }
                            if (f != null) useLan(f) else app.fail(ApiError(0, "No HoReCa One PC at $a"))
                        }
                    }
                }
            }
        }
        Text("HoReCa One · Help $HELP", Modifier.fillMaxWidth().padding(vertical = 16.dp), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodySmall, color = T.sub)
    }
}

@Composable
private fun ShopRow(name: String, sub: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(T.muted).clickable { onClick() }.padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.titleMedium, color = T.text)
            Text(sub, style = MaterialTheme.typography.bodySmall, color = T.sub)
        }
        Icon(Icons.AutoMirrored.Rounded.ArrowForward, null, tint = T.accent)
    }
}

/** Mobile number + 4-digit PIN with a native keypad. */
@Composable
fun LoginScreen(app: AppState) {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    var phone by remember { mutableStateOf(app.store.phone) }
    var pin by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var err by remember { mutableStateOf("") }
    var shop by remember { mutableStateOf("") }
    val off = app.api.route == Route.OFF
    var password by remember { mutableStateOf("") }

    LaunchedEffect(Unit) {
        runCatching { app.api.preferLan() }
        if (app.api.route == Route.LAN) runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Discover.ping(app.store.lan, 2000) } }.getOrNull()?.let {
            shop = it.shop
            if (it.hotel.isNotEmpty()) { app.store.hotel = it.hotel; if (it.cloud.isNotEmpty()) app.store.cloud = it.cloud }
        }
    }

    fun submit() {
        if (phone.length != 10) { err = "Enter your 10-digit mobile number"; return }
        scope.launch {
            busy = true; err = ""
            try {
                val o = if (off) app.api.call("owner-login", JSONObject().put("phone", phone).put("password", password))
                else app.api.call("login", JSONObject().put("phone", phone).put("pin", pin).put("device", Discover.device()))
                app.store.phone = phone
                app.signedIn(o)
                app.ok("Welcome, ${o.optString("name")}")
            } catch (e: Exception) {
                err = e.message ?: "Please try again"; pin = ""
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
            }
            busy = false
        }
    }

    Column(
        Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Brand(
            (shop.ifEmpty { app.me?.shop ?: "" }).ifEmpty { if (app.store.hotel.isNotEmpty()) "Shop ${app.store.hotel}" else "Sign in" } +
                when (app.api.route) { Route.LAN -> " · on Wi-Fi"; Route.CLOUD -> " · over internet"; Route.OFF -> " · shop PC is off" },
        )
        Field(phone, { v -> phone = v.filter { it.isDigit() }.takeLast(10); err = "" }, "Mobile number", keyboard = KeyboardType.Phone, big = true, leading = Icons.Rounded.Phone)
        Spacer(Modifier.height(18.dp))
        if (off) {
            Text("The shop PC is off. Owner: sign in with your cloud password to see today's numbers.", style = MaterialTheme.typography.bodySmall, color = T.sub, textAlign = TextAlign.Center)
            Spacer(Modifier.height(12.dp))
            Field(password, { password = it; err = "" }, "Cloud password", secret = true, keyboard = KeyboardType.Password)
            Spacer(Modifier.height(14.dp))
            PillButton("Sign in", Modifier.fillMaxWidth(), busy = busy, enabled = password.isNotEmpty()) { submit() }
        } else {
            Label("PIN")
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                repeat(4) { i ->
                    Box(Modifier.size(16.dp).clip(CircleShape).background(if (i < pin.length) T.accent else T.muted))
                }
            }
            Spacer(Modifier.height(22.dp))
            val keys = listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", "<")
            keys.chunked(3).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(18.dp), modifier = Modifier.padding(vertical = 7.dp)) {
                    row.forEach { k ->
                        Box(
                            Modifier.size(76.dp).clip(CircleShape).background(if (k.isEmpty()) androidx.compose.ui.graphics.Color.Transparent else T.card)
                                .clickable(enabled = k.isNotEmpty() && !busy) {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    err = ""
                                    if (k == "<") pin = pin.dropLast(1)
                                    else if (pin.length < 4) { pin += k; if (pin.length == 4) submit() }
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            if (k == "<") Icon(Icons.AutoMirrored.Rounded.Backspace, "Delete", tint = T.text)
                            else if (k.isNotEmpty()) Text(k, fontSize = 28.sp, color = T.text, style = MaterialTheme.typography.titleLarge)
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        if (busy && !off) Text("Signing in…", color = T.sub, style = MaterialTheme.typography.bodySmall)
        if (err.isNotEmpty()) Text(err, color = T.danger, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
        Spacer(Modifier.height(12.dp))
        Text("Change shop", Modifier.clickable { app.go(Screen.Connect) }.padding(10.dp), color = T.accent, style = MaterialTheme.typography.labelLarge)
        Text("PIN: from the owner (Settings → Users) · Help $HELP", Modifier.padding(bottom = 20.dp), color = T.sub, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
    }
}
