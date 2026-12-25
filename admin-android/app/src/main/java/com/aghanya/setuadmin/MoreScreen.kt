package com.aghanya.setuadmin

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.LockOpen
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.SystemUpdate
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
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

@Composable
fun MoreScreen(app: AppState) {
    val scope = rememberCoroutineScope()
    var lock by remember { mutableStateOf(app.store.lock) }
    var update by remember { mutableStateOf<String?>(null) }
    LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { Header("More") }
        item {
            SCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SetuMark(52.dp)
                    Spacer(Modifier.width(14.dp))
                    Column {
                        Text("Setu Pro Admin", style = MaterialTheme.typography.titleLarge, color = T.text)
                        Text("Aghanya Devanya Enterprises · v" + BuildConfig.VERSION_NAME, style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                }
            }
        }
        item {
            SCard(padding = 6.dp) {
                Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconTile(Icons.Rounded.Fingerprint, Tile.blue)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Phone lock on open", style = MaterialTheme.typography.titleMedium, color = T.text)
                        Text("Fingerprint or PIN before Super Admin opens", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    }
                    SetuSwitch(lock) { lock = it; app.store.lock = it }
                }
                Divider()
                Line(Icons.Rounded.History, Tile.indigo, "Activity log", "Every change made in Super Admin", "") { app.go(Screen.Audit) }
                Divider()
                Line(Icons.Rounded.LockOpen, Tile.orange, "Clear Admin Key locks", "Use when a device kept trying a wrong key", "") {
                    scope.launch { runCatching { app.api.call("unlock") }.onSuccess { app.ok("Locks cleared") }.onFailure { app.fail(it) } }
                }
                Divider()
                Line(Icons.Rounded.SystemUpdate, Tile.teal, "App update", update ?: "Check for a newer version of this app", "") {
                    scope.launch {
                        update = "Checking…"
                        val r = latestApk()
                        update = when {
                            r == null -> "Could not check. Try again."
                            newer(r.first, BuildConfig.VERSION_NAME) -> { app.web(r.second); "Version ${r.first} is downloading. Open it to install." }
                            else -> "You have the latest version (${BuildConfig.VERSION_NAME})"
                        }
                    }
                }
                Divider()
                Line(Icons.Rounded.Phone, Tile.green, "Helpline", HELP, "") { app.dial(HELP) }
            }
        }
        item { PillButton("Sign out", Modifier.fillMaxWidth(), Btn.Secondary, Icons.AutoMirrored.Rounded.Logout) { app.signOut() } }
    }
}

@Composable
fun AuditScreen(app: AppState) {
    var rows by remember { mutableStateOf<List<JSONObject>?>(null) }
    LaunchedEffect(Unit) { runCatching { rows = app.api.call("audit").optJSONArray("rows").objects() }.onFailure { app.fail(it) } }
    Column(Modifier.statusBarsPadding()) {
        TopBar(app, "Activity log", "Latest 300 changes")
        val r = rows
        LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (r == null) item { Loading() }
            else if (r.isEmpty()) item { Empty(Icons.Rounded.History, "No activity yet", "Changes made in Super Admin show here.") }
            else item {
                SCard(padding = 14.dp) {
                    r.forEachIndexed { i, a ->
                        if (i > 0) Divider()
                        Column(Modifier.padding(vertical = 6.dp)) {
                            Row {
                                Text(a.str("action"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                                Text(a.str("code"), style = MaterialTheme.typography.labelMedium, color = T.accent)
                            }
                            if (a.str("detail").isNotEmpty()) Text(a.str("detail"), style = MaterialTheme.typography.bodySmall, color = T.text)
                            Text("${dateTimeText(a.optLong("at"))} · ${a.str("actor")}", style = MaterialTheme.typography.bodySmall, color = T.sub)
                        }
                    }
                }
            }
        }
    }
}


/** Newest Setu Pro Admin APK on GitHub releases: (version, download URL), or null when offline. */
suspend fun latestApk(): Pair<String, String>? = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
    runCatching {
        val c = java.net.URL("https://api.github.com/repos/theinkthreadhub-crypto/Staydex/releases?per_page=30").openConnection() as java.net.HttpURLConnection
        c.connectTimeout = 15000; c.readTimeout = 20000
        c.setRequestProperty("Accept", "application/vnd.github+json")
        val arr = org.json.JSONArray(c.inputStream.bufferedReader().use { it.readText() })
        (0 until arr.length()).map { arr.getJSONObject(it) }
            .filter { it.optString("tag_name").startsWith("setu-admin-v") && !it.optBoolean("draft") }
            .mapNotNull { r ->
                val apk = r.optJSONArray("assets").objects().firstOrNull { it.optString("name").endsWith(".apk") } ?: return@mapNotNull null
                r.optString("tag_name").removePrefix("setu-admin-v") to apk.optString("browser_download_url")
            }
            .maxWithOrNull { a, b -> if (newer(a.first, b.first)) 1 else if (newer(b.first, a.first)) -1 else 0 }
    }.getOrNull()
}

fun newer(a: String, b: String): Boolean {
    val x = a.split('.').map { it.toIntOrNull() ?: 0 }; val y = b.split('.').map { it.toIntOrNull() ?: 0 }
    for (i in 0 until maxOf(x.size, y.size)) { val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }; if (d != 0) return d > 0 }
    return false
}
