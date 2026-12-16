package com.aghanya.setuadmin

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

@Composable
fun SetuSwitch(on: Boolean, onChange: (Boolean) -> Unit) = Switch(
    on, onChange,
    colors = SwitchDefaults.colors(checkedTrackColor = T.success, checkedThumbColor = Color.White, uncheckedTrackColor = T.muted,
        uncheckedThumbColor = Color.White, uncheckedBorderColor = T.muted),
)

/** Which features the client bought and the business type: makes the HoReCa One plan key and sends it to the shop PC. */
@Composable
fun PlanKeyScreen(app: AppState, code: String) {
    val scope = rememberCoroutineScope()
    val c = app.client(code)
    var loaded by remember { mutableStateOf(false) }
    var edition by remember { mutableStateOf("restaurant") }
    var business by remember { mutableStateOf(c?.phone ?: "") }
    val on = remember { mutableStateListOf<String>() }
    var key by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    LaunchedEffect(code) {
        runCatching { app.api.call("planKey", JSONObject().put("code", code)) }.onSuccess { j ->
            j.optJSONObject("plan")?.let { p ->
                edition = p.str("edition").ifEmpty { edition }
                business = p.str("business").ifEmpty { business }
                on.clear(); on.addAll(p.optJSONArray("features").strings())
                key = p.str("key")
            } ?: run { if (c?.btype == "hotel") edition = "hotel" }
            loaded = true
        }.onFailure { app.fail(it) }
    }

    Column(Modifier.statusBarsPadding().imePadding()) {
        TopBar(app, "Features & type", c?.name ?: code)
        if (!loaded) { Loading(); return@Column }
        LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                SCard {
                    Label("Business type")
                    Spacer(Modifier.height(8.dp))
                    Segmented(Editions, edition) { edition = it }
                    Spacer(Modifier.height(6.dp))
                    Text("The client cannot change this on the PC. Hotel always includes Bookings.", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    Spacer(Modifier.height(14.dp))
                    Label("Business ID (owner's mobile)")
                    Spacer(Modifier.height(8.dp))
                    Field(business, { business = it.filter(Char::isDigit).take(10) }, "10-digit mobile", keyboard = KeyboardType.Phone, leading = Icons.Rounded.Phone)
                    Text("Must match the Business ID shown on the shop PC.", style = MaterialTheme.typography.bodySmall, color = T.sub, modifier = Modifier.padding(top = 6.dp))
                }
            }
            item {
                SCard(padding = 8.dp) {
                    Row(Modifier.fillMaxWidth().padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text("Features (${on.size} of ${PlanFeatures.size})", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, color = T.text)
                        Text(if (on.size == PlanFeatures.size) "None" else "All", style = MaterialTheme.typography.labelLarge, color = T.accent,
                            modifier = Modifier.clickable { if (on.size == PlanFeatures.size) on.clear() else { on.clear(); on.addAll(PlanFeatures.map { it.first }) } }.padding(6.dp))
                    }
                    PlanFeatures.forEachIndexed { i, (k, label) ->
                        if (i > 0) Divider()
                        Row(Modifier.fillMaxWidth().clickable { if (k in on) on.remove(k) else on.add(k) }.padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically) {
                            Text(label, Modifier.weight(1f).padding(end = 12.dp), style = MaterialTheme.typography.bodyLarge, color = T.text)
                            SetuSwitch(k in on) { v -> if (v) on.add(k) else on.remove(k) }
                        }
                    }
                }
            }
            item {
                PillButton("Make key and send to PC", Modifier.fillMaxWidth(), icon = Icons.Rounded.Key, busy = busy, enabled = business.length == 10) {
                    scope.launch {
                        app.act({ busy = it }) {
                            val feats = PlanFeatures.map { it.first }.filter { it in on }
                            val r = app.api.call("planKey", JSONObject().put("code", code).put("edition", edition).put("business", business).put("features", JSONArray(feats)))
                            key = r.str("key")
                            app.ok("Key sent. The shop PC picks it up within 10 minutes.")
                        }
                    }
                }
            }
            if (key.isNotEmpty()) item {
                SCard {
                    Label("Current plan key")
                    Spacer(Modifier.height(8.dp))
                    KeyBox(app, key, c?.phone ?: business, "Your HoReCa One plan key for ${c?.name ?: code}:\n$key\nIt reaches the counter PC by itself when it is online. Otherwise enter it on the PC in Settings.")
                }
            }
        }
    }
}
