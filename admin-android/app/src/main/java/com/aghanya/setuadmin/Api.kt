package com.aghanya.setuadmin

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

const val CLOUD_URL = "https://setu-cloud.theinkthreadhub.workers.dev"
const val HELP = "92772 08955"
const val DAY = 86_400_000L

/**
 * What this phone keeps: the Super Admin Key and the authenticator session, both encrypted with a key that
 * lives in the phone's Android Keystore (it cannot be copied off the phone). No backup (allowBackup=false).
 */
class Store(ctx: Context) {
    private val p = ctx.getSharedPreferences("setu-admin", Context.MODE_PRIVATE)
    private val alias = "setu-admin-store"

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(alias, null) as? SecretKey)?.let { return it }
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        g.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return g.generateKey()
    }

    private fun put(k: String, v: String) {
        if (v.isEmpty()) { p.edit().remove(k).apply(); return }
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        val out = c.iv + c.doFinal(v.toByteArray())
        p.edit().putString(k, Base64.encodeToString(out, Base64.NO_WRAP)).apply()
    }

    private fun get(k: String): String = runCatching {
        val b = Base64.decode(p.getString(k, null) ?: return "", Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, b, 0, 12)) }
        String(c.doFinal(b, 12, b.size - 12))
    }.getOrDefault("")

    var adminKey: String get() = get("k"); set(v) = put("k", v)
    var otp: String get() = get("o"); set(v) = put("o", v)
    var lock: Boolean get() = p.getBoolean("lock", true); set(v) = p.edit().putBoolean("lock", v).apply()
    fun signOut() { adminKey = ""; otp = "" }
}

class ApiError(val code: Int, override val message: String, val tag: String = "", val body: JSONObject = JSONObject()) : Exception(message)

/** Super Admin API of the Setu cloud (the same calls as the Super Admin web page). */
class Api(val store: Store) {
    private fun http(path: String, body: JSONObject): Pair<Int, String> {
        val c = URL(CLOUD_URL + path).openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 15000
            c.readTimeout = 40000
            c.useCaches = false
            c.requestMethod = "POST"
            c.doOutput = true
            c.setRequestProperty("Accept", "application/json")
            c.setRequestProperty("Content-Type", "application/json")
            c.setRequestProperty("X-Setu-Admin", store.adminKey)
            if (store.otp.isNotEmpty()) c.setRequestProperty("X-Setu-Otp", store.otp)
            c.outputStream.use { it.write(body.toString().toByteArray()) }
            val code = c.responseCode
            val text = (if (code >= 400) c.errorStream else c.inputStream)?.bufferedReader()?.use { it.readText() } ?: ""
            return code to text
        } finally { c.disconnect() }
    }

    suspend fun call(path: String, body: JSONObject = JSONObject()): JSONObject = withContext(Dispatchers.IO) {
        val (code, text) = try { http("/api/admin/$path", body) } catch (e: IOException) {
            throw ApiError(0, "No internet. Check the phone's connection and try again.")
        }
        val j = runCatching { JSONObject(text) }.getOrDefault(JSONObject())
        if (code in 200..299) return@withContext j
        val err = j.optString("error")
        throw when {
            code == 401 && err == "otp" -> ApiError(401, "Enter the code from your authenticator app", "otp", j)
            code == 401 && err == "admin key" -> ApiError(401, "Wrong Admin Key", "key", j)
            code == 401 -> ApiError(401, err.ifEmpty { "Not allowed" }, "code", j)
            else -> ApiError(code, err.ifEmpty { "Server error ($code). Try again." }, j.optString("code"), j)
        }
    }

    fun opId() = UUID.randomUUID().toString().replace("-", "").take(24)
}

fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }
fun JSONArray?.strings(): List<String> = if (this == null) emptyList() else (0 until length()).map { optString(it) }
