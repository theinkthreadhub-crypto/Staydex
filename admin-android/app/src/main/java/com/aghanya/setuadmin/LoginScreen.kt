package com.aghanya.setuadmin

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Phone
import androidx.compose.material.icons.rounded.Shield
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The Setu Pro mark: a white S over a blue bar on an ink tile. */
@Composable
fun SetuMark(size: Dp = 72.dp) {
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.225f)).background(Color(0xFF1D1D1F)), contentAlignment = Alignment.Center) {
        Text("S", color = Color.White, fontFamily = Jakarta, fontWeight = FontWeight.ExtraBold, fontSize = (size.value * 0.56f).sp,
            modifier = Modifier.offset(y = -(size * 0.06f)))
        Box(Modifier.align(Alignment.BottomCenter).padding(bottom = size * 0.15f).width(size * 0.43f).height(size * 0.085f)
            .clip(Pill).background(Color(0xFF0A84FF)))
    }
}

@Composable
fun Brand() {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        SetuMark(80.dp)
        Spacer(Modifier.height(16.dp))
        Text(buildBrand(), style = MaterialTheme.typography.headlineLarge, color = T.text)
        Text("SUPER ADMIN", style = MaterialTheme.typography.labelMedium.copy(letterSpacing = 3.sp), color = T.sub)
    }
}

@Composable
private fun buildBrand() = androidx.compose.ui.text.buildAnnotatedString {
    append("Setu ")
    pushStyle(androidx.compose.ui.text.SpanStyle(color = T.accent)); append("Pro"); pop()
}

@Composable
fun LoginScreen(app: AppState) {
    val scope = rememberCoroutineScope()
    var key by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var needCode by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }

    fun go() = scope.launch {
        app.act({ busy = it }) {
            app.store.adminKey = key.trim()
            if (needCode) {
                val s = app.api.call("totp/login", JSONObject().put("code", code.trim())).optString("session")
                app.store.otp = s
            }
            try {
                app.refresh()
                app.tab = Tab.Home
                app.reset(Screen.Main)
                app.ok("Signed in")
            } catch (e: ApiError) {
                if (e.tag == "otp") { needCode = true; app.ok("Admin Key is right. Now the authenticator code.") }
                else { app.store.signOut(); throw e }
            }
        }
    }

    Column(
        Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Spacer(Modifier.height(40.dp))
        Brand()
        Spacer(Modifier.height(12.dp))
        SCard {
            Text("Sign in", style = MaterialTheme.typography.titleLarge, color = T.text)
            Text("Use the same Admin Key as the Super Admin page.", style = MaterialTheme.typography.bodyMedium, color = T.sub)
            Spacer(Modifier.height(14.dp))
            Field(key, { key = it }, "Admin Key", secret = true, leading = Icons.Rounded.Key, onDone = { if (!needCode && key.isNotBlank()) go() })
            if (needCode) {
                Spacer(Modifier.height(10.dp))
                Field(code, { code = it.filter(Char::isDigit).take(6) }, "6-digit authenticator code", keyboard = KeyboardType.NumberPassword,
                    big = true, leading = Icons.Rounded.Shield, onDone = { if (code.length == 6) go() })
            }
            Spacer(Modifier.height(14.dp))
            PillButton(if (needCode) "Verify and open" else "Sign in", Modifier.fillMaxWidth(), busy = busy,
                enabled = key.isNotBlank() && (!needCode || code.length == 6)) { go() }
        }
        Text("The key is kept encrypted on this phone only. The app asks for your phone's screen lock each time it opens.",
            style = MaterialTheme.typography.bodySmall, color = T.sub, textAlign = TextAlign.Center, modifier = Modifier.padding(horizontal = 12.dp))
        PillButton("Help: $HELP", kind = Btn.Ghost, icon = Icons.Rounded.Phone) { app.dial(HELP) }
    }
}

@Composable
fun LockedScreen(askUnlock: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Brand()
        Spacer(Modifier.height(28.dp))
        PillButton("Unlock", icon = Icons.Rounded.Lock) { askUnlock() }
    }
}
