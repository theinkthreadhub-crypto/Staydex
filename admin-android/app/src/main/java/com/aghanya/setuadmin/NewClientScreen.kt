package com.aghanya.setuadmin

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Badge
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material.icons.rounded.Storefront
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

private val Types = listOf("restaurant" to "Restaurant", "cafe" to "Cafe", "hotel" to "Hotel", "cloudkitchen" to "Kitchen")

@Composable
fun NewClientScreen(app: AppState) {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("") }
    var owner by remember { mutableStateOf("") }
    var phone by remember { mutableStateOf("") }
    var type by remember { mutableStateOf("restaurant") }
    var offline by remember { mutableStateOf(false) }
    var days by remember { mutableStateOf(14) }
    var paid by remember { mutableStateOf(false) }
    var iid by remember { mutableStateOf("") }
    var lic by remember { mutableStateOf("1y") }
    var idem by remember { mutableStateOf(app.api.opId()) }
    var busy by remember { mutableStateOf(false) }
    var dup by remember { mutableStateOf("") }
    var done by remember { mutableStateOf<JSONObject?>(null) }

    fun create(allowDup: Boolean) = scope.launch {
        app.act({ busy = it }) {
            val b = JSONObject().put("idemKey", idem).put("hotelName", name.trim()).put("ownerName", owner.trim()).put("phone", phone)
                .put("businessType", type).put("checkPhone", true).put("allowDuplicatePhone", allowDup)
            if (offline) b.put("offline", true).put("installId", iid.trim().uppercase()).put("licPlan", lic)
            else b.put("days", days).put("paid", paid)
            try {
                done = app.api.call("create", b)
                app.ok("Client created"); app.refresh()
            } catch (e: ApiError) {
                if (e.tag == "PHONE_IN_USE") { dup = e.message; idem = app.api.opId() } else { if (e.tag != "IN_PROGRESS") idem = app.api.opId(); throw e }
            }
        }
    }

    Column(Modifier.statusBarsPadding().imePadding()) {
        TopBar(app, if (done == null) "New client" else "Client ready")
        LazyColumn(contentPadding = ScreenPad, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val d = done
            if (d != null) {
                item { DoneCard(app, d, name, phone) }
                return@LazyColumn
            }
            item {
                SCard {
                    Label("Business")
                    Spacer(Modifier.height(8.dp))
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Field(name, { name = it }, "Business name", leading = Icons.Rounded.Storefront)
                        Field(owner, { owner = it }, "Owner name", leading = Icons.Rounded.Person)
                        Field(phone, { phone = it.filter(Char::isDigit).take(10); dup = "" }, "Owner mobile (10 digits)", keyboard = KeyboardType.Phone, leading = Icons.Rounded.Phone)
                        Segmented(Types, type) { type = it }
                    }
                }
            }
            item {
                SCard {
                    Label("How the shop runs")
                    Spacer(Modifier.height(8.dp))
                    Segmented(listOf(false to "With internet", true to "Offline PC"), offline) { offline = it }
                    Spacer(Modifier.height(12.dp))
                    if (offline) {
                        Field(iid, { iid = it.uppercase().take(14) }, "Install ID (SETU-AB12-CD34)", leading = Icons.Rounded.Computer)
                        Spacer(Modifier.height(10.dp))
                        Segmented(LicPlans.map { it.first to it.second.replace(" months", " mo").replace(" month", " mo") }, lic) { lic = it }
                        Text("Makes the licence key for this PC in the same step.", style = MaterialTheme.typography.bodySmall, color = T.sub)
                    } else {
                        Segmented(listOf(7 to "7 days", 14 to "14 days", 30 to "1 mo", 365 to "1 year"), days) { days = it }
                        Spacer(Modifier.height(10.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text("Already paid", style = MaterialTheme.typography.titleMedium, color = T.text)
                                Text(if (paid) "Starts as an active plan" else "Starts as a free trial", style = MaterialTheme.typography.bodySmall, color = T.sub)
                            }
                            SetuSwitch(paid) { paid = it }
                        }
                    }
                }
            }
            if (dup.isNotEmpty()) item {
                SCard {
                    Text(dup, style = MaterialTheme.typography.bodyMedium, color = T.warning)
                    Spacer(Modifier.height(10.dp))
                    PillButton("Add as another outlet of this owner", Modifier.fillMaxWidth(), Btn.Secondary, busy = busy) { create(true) }
                }
            }
            item {
                val okForm = name.trim().length >= 2 && owner.isNotBlank() && phone.length == 10 &&
                    (!offline || Regex("^SETU-[A-Z0-9]{4}-[A-Z0-9]{4}$").matches(iid.trim()))
                PillButton("Create client", Modifier.fillMaxWidth(), busy = busy, enabled = okForm && dup.isEmpty()) { create(false) }
            }
        }
    }
}

@Composable
private fun DoneCard(app: AppState, d: JSONObject, name: String, phone: String) {
    val code = d.str("code")
    SCard {
        IconTileOk()
        Spacer(Modifier.height(12.dp))
        Text(name, style = MaterialTheme.typography.titleLarge, color = T.text)
        KV("Client code", code, bold = true)
        if (d.optBoolean("offline")) {
            KV("Licence", d.str("label"))
            Spacer(Modifier.height(10.dp))
            KeyBox(app, d.str("key"), phone, "Welcome to HoReCa One, $name!\nYour licence key:\n${d.str("key")}\nEnter it on the counter PC. Help: $HELP")
        } else {
            KV("Login ID", d.str("loginId"))
            KV("Username", d.str("username"))
            val pw = d.str("ownerPassword")
            if (pw.isNotEmpty()) KV("Password", pw, bold = true)
            Text("The password is shown only now. The owner sets a new one at first sign-in.", style = MaterialTheme.typography.bodySmall, color = T.sub)
            Spacer(Modifier.height(12.dp))
            val card = "Welcome to HoReCa One, $name!\nLogin ID: ${d.str("loginId")}\nUsername: ${d.str("username")}" +
                (if (pw.isNotEmpty()) "\nPassword: $pw" else "") + "\nHelp: $HELP"
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton("WhatsApp", Modifier.weight(1f), Btn.Success, height = 46.dp) { app.whatsapp(phone, card) }
                PillButton("Share", Modifier.weight(1f), Btn.Secondary, height = 46.dp) { app.share(card) }
            }
        }
        Spacer(Modifier.height(12.dp))
        PillButton("Open client", Modifier.fillMaxWidth(), Btn.Ghost, icon = Icons.Rounded.Badge, height = 44.dp) {
            app.back(); app.go(Screen.Client(code))
        }
    }
}

@Composable
private fun IconTileOk() = IconTile(Icons.Rounded.Storefront, Tile.green, 52.dp)
