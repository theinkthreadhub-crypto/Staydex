package com.aghanya.horecaone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Phone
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Settle a table: amount with GST, discount, how the guest paid, customer for Due or WhatsApp; prints at the counter. */
@Composable
fun SettleScreen(app: AppState, table: Long, name: String) {
    val me = app.me ?: return
    val scope = rememberCoroutineScope()
    var t by remember { mutableStateOf<JSONObject?>(null) }
    var disc by remember { mutableStateOf("") }
    var mode by remember { mutableStateOf("Cash") }
    var customer by remember { mutableStateOf("") }
    var phone by remember { mutableStateOf("") }
    var wa by remember { mutableStateOf(true) }
    var print by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    val discount = ((disc.toDoubleOrNull() ?: 0.0) * 100).toLong()

    LaunchedEffect(discount) {
        delay(250)
        try { t = app.api.call("order/$table/preview", JSONObject().put("discount", discount)) } catch (e: Exception) { app.fail(e) }
    }
    val modes = buildList { add("Cash"); add("UPI"); add("Card"); if (me.can("due")) add("Credit") }

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundIcon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") { app.back() }
            Spacer(Modifier.width(12.dp))
            Column {
                Label("Settle bill")
                Text(name, style = MaterialTheme.typography.headlineLarge, color = T.text)
            }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            SCard {
                Label("To pay")
                Text(t?.let { inr(it.optLong("total")) } ?: "…", style = MaterialTheme.typography.displayLarge, color = T.text)
                t?.let {
                    Spacer(Modifier.height(8.dp))
                    KV("Items", inr(it.optLong("subtotal")))
                    if (it.optLong("discount") > 0) KV("Discount", "−" + inr(it.optLong("discount")), color = T.success)
                    KV("GST", inr(it.optLong("gst")))
                    if (it.optLong("round_off") != 0L) KV("Round off", inr(it.optLong("round_off")))
                }
            }
            SCard {
                Label("Paid by")
                Spacer(Modifier.height(10.dp))
                Segmented(modes.map { it to if (it == "Credit") "Due" else it }, mode) { mode = it }
                if (me.can("discount")) {
                    Spacer(Modifier.height(14.dp))
                    Label("Discount (₹)")
                    Spacer(Modifier.height(6.dp))
                    Field(disc, { v -> disc = v.filter { it.isDigit() || it == '.' }.take(8) }, "0", keyboard = KeyboardType.Decimal)
                }
            }
            SCard {
                Label(if (mode == "Credit") "Customer (needed for Due)" else "Customer (optional)")
                Spacer(Modifier.height(8.dp))
                Field(customer, { customer = it.take(60) }, "Name", leading = Icons.Rounded.Person)
                Spacer(Modifier.height(8.dp))
                Field(phone, { v -> phone = v.filter { it.isDigit() }.takeLast(10) }, "Mobile number", keyboard = KeyboardType.Phone, leading = Icons.Rounded.Phone)
                Spacer(Modifier.height(8.dp))
                Toggle("Send the bill on WhatsApp", wa && phone.length == 10, enabled = phone.length == 10) { wa = it }
                Toggle("Print at the counter", print) { print = it }
            }
            Spacer(Modifier.height(8.dp))
        }
        PillButton(
            "Confirm ${t?.let { inr(it.optLong("total")) } ?: ""}",
            Modifier.fillMaxWidth().padding(16.dp),
            kind = Btn.Success, icon = Icons.Rounded.CheckCircle, busy = busy, height = 58.dp,
            enabled = t != null && (mode != "Credit" || (customer.isNotBlank() && phone.length == 10)),
        ) {
            scope.launch {
                busy = true
                try {
                    val r = app.api.call(
                        "order/$table/bill",
                        JSONObject().put("mode", mode).put("discount", discount).put("customer", customer).put("phone", phone).put("whatsapp", wa && phone.length == 10).put("print", print),
                    )
                    app.ok("Bill ${r.optString("no")} · ${inr(r.optLong("total"))}" + if (print && !r.optBoolean("printed")) " (not printed${r.optString("print_error").let { e -> if (e.isEmpty()) "" else ": $e" }})" else "")
                    app.tick++
                    app.back(); app.back()
                } catch (e: Exception) { app.fail(e) }
                busy = false
            }
        }
    }
}

@Composable
fun Toggle(text: String, on: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = if (enabled) T.text else T.sub)
        Switch(on, onChange, enabled = enabled, colors = SwitchDefaults.colors(checkedTrackColor = T.success, checkedThumbColor = androidx.compose.ui.graphics.Color.White))
    }
}
