package com.aghanya.horecaone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AddCircle
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.ReceiptLong
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import kotlinx.coroutines.delay

sealed class Screen {
    data object Connect : Screen()
    data object Login : Screen()
    data object Main : Screen()
    data class Order(val table: Long, val name: String) : Screen()
    data class Settle(val table: Long, val name: String) : Screen()
    data class Bill(val no: String) : Screen()
}

enum class Tab(val label: String, val icon: ImageVector) { Home("Home", Icons.Rounded.Home), Tables("Tables", Icons.Rounded.GridView), Bills("Bills", Icons.Rounded.ReceiptLong), More("More", Icons.Rounded.MoreHoriz) }

/** App-wide state: connection, the signed-in person, the screen stack and the one toast after every action. */
class AppState(val store: Store) {
    val api = Api(store)
    var me by mutableStateOf(Me.parse(store.me))
    val stack = mutableStateListOf<Screen>()
    var tab by mutableStateOf(Tab.Home)
    var toast by mutableStateOf<Pair<String, Boolean>?>(null)
    var tick by mutableStateOf(0)       // bumped to make lists reload
    var menuCache: List<Item> = emptyList()

    fun go(s: Screen) { stack.add(s) }
    fun back(): Boolean = if (stack.size > 1) { stack.removeAt(stack.lastIndex); true } else false
    fun reset(s: Screen) { stack.clear(); stack.add(s) }
    fun ok(msg: String) { toast = msg to true }
    fun fail(e: Throwable) {
        if (e is ApiError && e.code == 401 && api.route != Route.OFF) { signOut(); toast = e.message to false; return }
        toast = (e.message ?: "Something went wrong") to false
    }
    fun signedIn(o: org.json.JSONObject) {
        store.token = o.optString("token")
        val m = Me.of(o); me = m; store.me = m.json()
        tab = Tab.Home; reset(Screen.Main)
    }
    fun signOut() { store.signOut(); me = null; reset(Screen.Login) }
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(Color.Transparent.hashCode(), Color.Transparent.hashCode()))
        val app = AppState(Store(this))
        app.reset(
            when {
                app.store.lan.isEmpty() && app.store.hotel.isEmpty() -> Screen.Connect
                app.me == null || app.store.token.isEmpty() -> Screen.Login
                else -> Screen.Main
            },
        )
        setContent { HoReCaTheme { Root(app) } }
    }
}

@Composable
fun Root(app: AppState) {
    LaunchedEffect(Unit) { runCatching { app.api.preferLan() } }
    BackHandler(enabled = app.stack.size > 1 || (app.stack.lastOrNull() == Screen.Main && app.tab != Tab.Home)) {
        if (!app.back()) app.tab = Tab.Home
    }
    Box(Modifier.fillMaxSize().background(T.page)) {
        val top = app.stack.lastOrNull() ?: Screen.Connect
        AnimatedContent(
            targetState = top,
            transitionSpec = {
                val fwd = app.stack.size > 1 && targetState == app.stack.last() && initialState != targetState && app.stack.contains(initialState)
                if (fwd) (slideInHorizontally(tween(260)) { it / 3 } + fadeIn(tween(200))) togetherWith (slideOutHorizontally(tween(260)) { -it / 6 } + fadeOut(tween(160)))
                else (slideInHorizontally(tween(260)) { -it / 6 } + fadeIn(tween(200))) togetherWith (slideOutHorizontally(tween(260)) { it / 3 } + fadeOut(tween(160)))
            },
            label = "screens",
        ) { s ->
            Box(Modifier.fillMaxSize().background(T.page)) {
                when (s) {
                    Screen.Connect -> ConnectScreen(app)
                    Screen.Login -> LoginScreen(app)
                    Screen.Main -> MainScreen(app)
                    is Screen.Order -> OrderScreen(app, s.table, s.name)
                    is Screen.Settle -> SettleScreen(app, s.table, s.name)
                    is Screen.Bill -> BillScreen(app, s.no)
                }
            }
        }
        ToastHost(app)
    }
}

@Composable
fun MainScreen(app: AppState) {
    val me = app.me ?: return
    val tabs = Tab.entries.filter { (it != Tab.Bills || me.can("reports")) && (it != Tab.Tables || app.api.route != Route.OFF || me.can("billing")) }
    // While the shop PC is off, look every 15 s whether it is back; then everything works live again.
    LaunchedEffect(app.api.route) {
        while (app.api.route == Route.OFF) {
            delay(15000)
            val pc = runCatching { app.api.call("state").optBoolean("pc") }.getOrDefault(false)
            if (pc) { app.api.route = Route.CLOUD; app.tick++; app.ok("Shop PC is on again") }
        }
    }
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().statusBarsPadding()) {
            when (app.tab) {
                Tab.Home -> HomeScreen(app)
                Tab.Tables -> if (app.api.route == Route.OFF) NewBillScreen(app) else TablesScreen(app)
                Tab.Bills -> BillsScreen(app)
                Tab.More -> MoreScreen(app)
            }
        }
        // floating glass tab bar
        Row(
            Modifier
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 10.dp)
                .fillMaxWidth()
                .height(64.dp)
                .shadow(12.dp, Pill, ambientColor = Color(0x22000000), spotColor = Color(0x33000000))
                .clip(Pill)
                .background(T.card.copy(alpha = 0.96f))
                .padding(6.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            tabs.forEach { t ->
                val on = t == app.tab
                Column(
                    Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .clip(Pill)
                        .background(if (on) T.accent.copy(alpha = 0.12f) else Color.Transparent)
                        .clickable(remember { MutableInteractionSource() }, null) { app.tab = t }
                        .padding(vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    val off = t == Tab.Tables && app.api.route == Route.OFF
                    val label = if (off) "New bill" else t.label
                    Icon(if (off) Icons.Rounded.AddCircle else t.icon, label, tint = if (on) T.accent else T.sub, modifier = Modifier.size(24.dp))
                    Text(label, style = MaterialTheme.typography.labelSmall, color = if (on) T.accent else T.sub)
                }
            }
        }
    }
}

@Composable
fun ToastHost(app: AppState) {
    val t = app.toast
    LaunchedEffect(t) { if (t != null) { delay(if (t.second) 2200 else 3800); app.toast = null } }
    Box(Modifier.fillMaxSize().statusBarsPadding().padding(top = 8.dp, start = 16.dp, end = 16.dp), contentAlignment = Alignment.TopCenter) {
        AnimatedVisibility(t != null, enter = slideInVertically { -it } + fadeIn(), exit = slideOutVertically { -it } + fadeOut()) {
            val (msg, ok) = t ?: ("" to true)
            Row(
                Modifier
                    .shadow(14.dp, Pill)
                    .clip(Pill)
                    .background(if (T.dark) Color(0xFF2C2C2E) else Color(0xFF1D1D1F))
                    .clickable { app.toast = null }
                    .padding(horizontal = 18.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(if (ok) Icons.Rounded.CheckCircle else Icons.Rounded.ErrorOutline, null, tint = if (ok) Color(0xFF30D158) else Color(0xFFFF453A), modifier = Modifier.size(20.dp))
                Spacer(Modifier.size(10.dp))
                Text(msg, color = Color.White, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

/** Reload every few seconds while the screen is open (live lists). */
@Composable
fun Live(key: Any?, every: Long = 5000, block: suspend () -> Unit) {
    val ctx = LocalContext.current
    LaunchedEffect(key) {
        while (true) {
            runCatching { block() }
            delay(every)
            if (ctx is ComponentActivity && !ctx.lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) {
                while (!ctx.lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) delay(1000)
            }
        }
    }
}
