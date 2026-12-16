package com.aghanya.horecaone

import android.content.Context
import android.content.SharedPreferences
import android.net.wifi.WifiManager
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

const val CLOUD_URL = "https://setu-cloud.theinkthreadhub.workers.dev"
const val HELP = "92772 08955"

/** What the phone remembers: where the shop PC is, the shop code for the internet, the sign-in. Never any secret of the shop. */
class Store(ctx: Context) {
    private val p: SharedPreferences = ctx.getSharedPreferences("horeca-native", Context.MODE_PRIVATE)
    var lan: String get() = p.getString("lan", "") ?: ""; set(v) = p.edit().putString("lan", v).apply()
    var hotel: String get() = p.getString("hotel", "") ?: ""; set(v) = p.edit().putString("hotel", v).apply()
    var cloud: String get() = p.getString("cloud", CLOUD_URL) ?: CLOUD_URL; set(v) = p.edit().putString("cloud", v).apply()
    var token: String get() = p.getString("token", "") ?: ""; set(v) = p.edit().putString("token", v).apply()
    var me: String get() = p.getString("me", "") ?: ""; set(v) = p.edit().putString("me", v).apply()
    var phone: String get() = p.getString("phone", "") ?: ""; set(v) = p.edit().putString("phone", v).apply()
    fun signOut() = p.edit().remove("token").remove("me").apply()
}

class ApiError(val code: Int, override val message: String, val tag: String = "") : Exception(message)

enum class Route { LAN, CLOUD, OFF }

/** The signed-in person: name, role and what the owner allowed (Settings → Users → permissions). */
data class Me(val name: String, val role: String, val shop: String, val perms: Set<String>) {
    fun can(p: String) = role == "owner" || p in perms
    fun json(): String = JSONObject().put("name", name).put("role", role).put("shop", shop).put("perms", JSONArray(perms.toList())).toString()
    companion object {
        fun of(o: JSONObject) = Me(o.optString("name"), o.optString("role"), o.optString("shop"), o.optJSONArray("perms").strings().toSet())
        fun parse(s: String): Me? = runCatching { of(JSONObject(s)) }.getOrNull()
    }
}

fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else (0 until length()).map { optString(it) }
fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

/**
 * Talks to the shop PC: on the shop Wi-Fi straight to http://<pc>:8787/m/api/…, away from the shop through the cloud
 * (/api/relay/m/… is handed to the PC). When the PC is off, the owner sees the cloud copy (/api/relay/c/…).
 */
class Api(val store: Store) {
    var route: Route by androidx.compose.runtime.mutableStateOf(if (store.lan.isNotEmpty()) Route.LAN else Route.CLOUD)

    private fun base(r: Route) = when (r) {
        Route.LAN -> "http://${store.lan}/m/api/"
        Route.CLOUD -> "${store.cloud}/api/relay/m/"
        Route.OFF -> "${store.cloud}/api/relay/c/"
    }

    private fun http(url: String, body: JSONObject?, timeout: Int, headers: Map<String, String> = emptyMap()): Pair<Int, String> {
        val c = URL(url).openConnection() as HttpURLConnection
        try {
            c.connectTimeout = timeout
            c.readTimeout = timeout + 20000
            c.useCaches = false
            c.setRequestProperty("Accept", "application/json")
            headers.forEach { (k, v) -> c.setRequestProperty(k, v) }
            if (body != null) {
                c.requestMethod = "POST"
                c.doOutput = true
                c.setRequestProperty("Content-Type", "application/json")
                c.outputStream.use { it.write(body.toString().toByteArray()) }
            }
            val code = c.responseCode
            val text = (if (code >= 400) c.errorStream else c.inputStream)?.bufferedReader()?.use { it.readText() } ?: ""
            return code to text
        } finally {
            c.disconnect()
        }
    }

    private fun headers(r: Route): Map<String, String> {
        val h = mutableMapOf("X-Setu-Token" to store.token)
        if (r != Route.LAN) h["X-Setu-Hotel"] = store.hotel
        return h
    }

    /** One call. On the Wi-Fi a dead PC address falls back to the internet when the shop code is known. */
    suspend fun call(path: String, body: JSONObject? = null): JSONObject = withContext(Dispatchers.IO) {
        var r = route
        val res = try {
            http(base(r) + path, body, if (r == Route.LAN) 4000 else 10000, headers(r))
        } catch (e: IOException) {
            if (r == Route.LAN && store.hotel.isNotEmpty()) {
                r = Route.CLOUD; route = r
                try { http(base(r) + path, body, 10000, headers(r)) } catch (e2: IOException) { throw ApiError(0, "No internet. Check Wi-Fi or mobile data.") }
            } else throw ApiError(0, if (r == Route.LAN) "Shop PC not reachable. Is HoReCa One open on the PC?" else "No internet. Check Wi-Fi or mobile data.")
        }
        val (code, text) = res
        val o = runCatching { JSONObject(text) }.getOrElse { JSONObject() }
        if (code >= 400) {
            val tag = o.optString("code")
            if (tag == "PC_OFFLINE" && r == Route.CLOUD) route = Route.OFF
            throw ApiError(code, o.optString("error").ifEmpty { if (code == 404) "Not available here" else "Something went wrong ($code)" }, tag)
        }
        o
    }

    /** Is the shop PC answering on the Wi-Fi? Switches to it when it does (faster, works without internet). */
    suspend fun preferLan(): Boolean {
        if (store.lan.isEmpty()) return false
        val ok = Discover.ping(store.lan, 1500) != null
        if (ok) route = Route.LAN else if (route == Route.LAN && store.hotel.isNotEmpty()) route = Route.CLOUD
        return ok
    }

    fun q(v: String): String = URLEncoder.encode(v, "UTF-8")
}

data class Found(val addr: String, val shop: String, val hotel: String, val cloud: String)
data class Hotel(val code: String, val name: String)

object Discover {
    /** GET /m/api/ping on one address; null when it is not a HoReCa One PC. */
    fun ping(addr: String, timeout: Int): Found? = try {
        val c = URL("http://$addr/m/api/ping").openConnection() as HttpURLConnection
        c.connectTimeout = timeout; c.readTimeout = timeout; c.useCaches = false
        try {
            if (c.responseCode != 200) null else {
                val o = JSONObject(c.inputStream.bufferedReader().use { it.readText() })
                if (o.optString("app") != "horeca-one") null else {
                    val cl = o.optJSONObject("cloud")
                    Found(addr, o.optString("shop"), cl?.optString("hotel") ?: "", cl?.optString("url") ?: "")
                }
            }
        } finally { c.disconnect() }
    } catch (e: Exception) { null }

    /** This phone's address on the local network: Wi-Fi first, else any private IPv4 (hotspot, Ethernet). */
    @Suppress("DEPRECATION")
    fun wifiIp(ctx: Context): String {
        val wifi = try {
            val w = ctx.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            val ip = w.connectionInfo.ipAddress
            if (ip == 0) "" else "${ip and 0xff}.${ip shr 8 and 0xff}.${ip shr 16 and 0xff}.${ip shr 24 and 0xff}"
        } catch (e: Exception) { "" }
        if (wifi.isNotEmpty()) return wifi
        return try {
            java.net.NetworkInterface.getNetworkInterfaces().toList().filter { it.isUp && !it.isLoopback }
                .flatMap { it.inetAddresses.toList() }.filterIsInstance<java.net.Inet4Address>()
                .firstOrNull { it.isSiteLocalAddress }?.hostAddress ?: ""
        } catch (e: Exception) { "" }
    }

    /** Looks for the shop PC on this Wi-Fi (x.x.x.1–254, port 8787), 32 addresses at a time. */
    suspend fun scan(ctx: Context, saved: String, onFound: (Found) -> Unit): List<Found> = withContext(Dispatchers.IO) {
        val hits = mutableListOf<Found>()
        if (saved.isNotEmpty()) ping(saved, 1500)?.let { hits += it; onFound(it) }
        val me = wifiIp(ctx)
        if (!Regex("""^\d+\.\d+\.\d+\.\d+$""").matches(me)) return@withContext hits
        val base = me.substringBeforeLast('.')
        val all = (1..254).map { "$base.$it:8787" }.filter { it != saved }
        for (part in all.chunked(32)) {
            val got = coroutineScope { part.map { a -> async { ping(a, 1200) } }.awaitAll() }
            got.filterNotNull().forEach { f -> if (hits.none { it.addr == f.addr }) { hits += f; onFound(f) } }
        }
        hits
    }

    /** Mobile number → the shops where it is the owner's or a user's number (HoReCa One cloud). */
    suspend fun byPhone(cloud: String, phone: String): List<Hotel> = withContext(Dispatchers.IO) {
        val c = URL("$cloud/api/app/find").openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 10000; c.readTimeout = 15000; c.requestMethod = "POST"; c.doOutput = true
            c.setRequestProperty("Content-Type", "text/plain")
            c.outputStream.use { it.write(JSONObject().put("phone", phone).toString().toByteArray()) }
            val code = c.responseCode
            val o = JSONObject((if (code >= 400) c.errorStream else c.inputStream).bufferedReader().use { it.readText() })
            if (code >= 400) throw ApiError(code, o.optString("error").ifEmpty { "Please try again" })
            o.optJSONArray("hotels").objects().map { Hotel(it.optString("code"), it.optString("name")) }
        } catch (e: IOException) {
            throw ApiError(0, "No internet. Check mobile data and try again.")
        } finally { c.disconnect() }
    }

    fun device(): String = "${Build.MANUFACTURER} ${Build.MODEL}".trim().take(60)
}
