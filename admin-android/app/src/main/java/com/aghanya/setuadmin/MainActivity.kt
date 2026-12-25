package com.aghanya.setuadmin

import android.app.KeyguardManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Storefront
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
import androidx.compose.ui.unit.dp
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import kotlinx.coroutines.delay
import org.json.JSONObject

sealed class Screen {
    data object Login : Screen()
    data object Locked : Screen()
    data object Main : Screen()
    data class Client(val code: String) : Screen()
    data class PlanKey(val code: String) : Screen()
    data class Remote(val code: String) : Screen()
    data class Ticket(val id: String) : Screen()
    data object NewClient : Screen()
    data object Audit : Screen()
}

enum class Tab(val label: String, val icon: ImageVector) {
    Home("Home", Icons.Rounded.Home), Clients("Clients", Icons.Rounded.Storefront), Tickets("Support", Icons.Rounded.Forum), More("More", Icons.Rounded.MoreHoriz)
}

/** App-wide state: sign-in, the client list, the screen stack and the one toast after every action. */
class AppState(val store: Store, val ctx: Context) {
    val api = Api(store)
    val stack = mutableStateListOf<Screen>()
    var tab by mutableStateOf(Tab.Home)
    var toast by mutableStateOf<Pair<String, Boolean>?>(null)
    var clients by mutableStateOf<List<Client>>(emptyList())
    var unread by mutableStateOf(0)
    var loaded by mutableStateOf(false)
    var tick by mutableStateOf(0)
    var filter by mutableStateOf("all")
    var tickets by mutableStateOf<List<JSONObject>>(emptyList())

    fun go(s: Screen) { stack.add(s) }
    fun back(): Boolean = if (stack.size > 1) { stack.removeAt(stack.lastIndex); true } else false
    fun reset(s: Screen) { stack.clear(); stack.add(s) }
    fun ok(msg: String) { toast = msg to true }
    fun fail(e: Throwable) {
        if (e is ApiError && e.code == 401 && e.tag != "code") { signOut(); toast = e.message to false; return }
        toast = (e.message ?: "Something went wrong") to false
    }
    fun signOut() { store.signOut(); clients = emptyList(); loaded = false; reset(Screen.Login) }
    fun client(code: String) = clients.firstOrNull { it.code == code }

    suspend fun refresh() {
        val j = api.call("hotels")
        clients = j.optJSONArray("hotels").objects().map { Client(it) }.filter { it.status != "deleted" }
        unread = j.optInt("ticketsUnread", 0)
        loaded = true
    }

    fun dial(phone: String) = open(Intent(Intent.ACTION_DIAL, Uri.parse("tel:" + phone.filter { it.isDigit() })))
    fun whatsapp(phone: String, text: String = "") {
        val n = phone.filter { it.isDigit() }.takeLast(10)
        open(Intent(Intent.ACTION_VIEW, Uri.parse("https://wa.me/91$n" + if (text.isNotEmpty()) "?text=" + Uri.encode(text) else "")))
    }
    fun web(url: String) = open(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
    fun share(text: String) = open(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Share"))
    fun copy(label: String, text: String) {
        (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(label, text))
        ok("$label copied")
    }
    private fun open(i: Intent) { runCatching { ctx.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.onFailure { toast = "No app on this phone can open it" to false } }
}

class MainActivity : ComponentActivity() {
    private lateinit var app: AppState
    private val unlock = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == RESULT_OK) app.reset(Screen.Main)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        // Keys and client data never show in screenshots or the recent-apps preview (release builds)
        if (!BuildConfig.DEBUG) window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(Color.Transparent.hashCode(), Color.Transparent.hashCode()))
        app = AppState(Store(this), applicationContext)
        app.reset(if (app.store.adminKey.isEmpty()) Screen.Login else Screen.Locked)
        setContent { SetuTheme { Root(app) { askUnlock() } } }
        if (app.store.adminKey.isNotEmpty()) askUnlock()
    }

    /** The phone's own screen lock (fingerprint / PIN) before the Super Admin opens. */
    @Suppress("DEPRECATION")
    fun askUnlock() {
        val km = getSystemService(KEYGUARD_SERVICE) as KeyguardManager
        val i = if (app.store.lock && km.isDeviceSecure) km.createConfirmDeviceCredentialIntent("Setu Pro Admin", "Unlock to open Super Admin") else null
        if (i == null) app.reset(Screen.Main) else unlock.launch(i)
    }
}

@Composable
fun Root(app: AppState, askUnlock: () -> Unit) {
    BackHandler(enabled = app.stack.size > 1 || (app.stack.lastOrNull() == Screen.Main && app.tab != Tab.Home)) {
        if (!app.back()) app.tab = Tab.Home
    }
    Box(Modifier.fillMaxSize().background(T.page)) {
        val top = app.stack.lastOrNull() ?: Screen.Login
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
                    Screen.Login -> LoginScreen(app)
                    Screen.Locked -> LockedScreen(askUnlock)
                    Screen.Main -> MainScreen(app)
                    is Screen.Client -> ClientScreen(app, s.code)
                    is Screen.PlanKey -> PlanKeyScreen(app, s.code)
                    is Screen.Remote -> RemoteScreen(app, s.code)
                    is Screen.Ticket -> TicketScreen(app, s.id)
                    Screen.NewClient -> NewClientScreen(app)
                    Screen.Audit -> AuditScreen(app)
                }
            }
        }
        ToastHost(app)
    }
}

@Composable
fun MainScreen(app: AppState) {
    // Live: the list (sync times, bills today, tickets) refreshes every 30 s while the app is open
    LaunchedEffect(app.tick) {
        while (true) {
            runCatching { app.refresh() }.onFailure { if (!app.loaded || (it is ApiError && it.code == 401)) app.fail(it) }
            delay(30000)
        }
    }
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().statusBarsPadding()) {
            when (app.tab) {
                Tab.Home -> HomeScreen(app)
                Tab.Clients -> ClientsScreen(app)
                Tab.Tickets -> TicketsScreen(app)
                Tab.More -> MoreScreen(app)
            }
        }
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
            Tab.entries.forEach { t ->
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
                    Box {
                        Icon(t.icon, t.label, tint = if (on) T.accent else T.sub, modifier = Modifier.size(24.dp))
                        if (t == Tab.Tickets && app.unread > 0) Box(Modifier.align(Alignment.TopEnd).size(9.dp).clip(CircleShape).background(T.danger))
                    }
                    Text(t.label, style = MaterialTheme.typography.labelSmall, color = if (on) T.accent else T.sub)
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

/** Runs an action with a busy flag; errors become the red toast. */
suspend fun AppState.act(setBusy: (Boolean) -> Unit, block: suspend () -> Unit) {
    setBusy(true)
    try { block() } catch (e: Throwable) { fail(e) } finally { setBusy(false) }
}

fun JSONObject.str(k: String) = optString(k).takeIf { it != "null" } ?: ""
