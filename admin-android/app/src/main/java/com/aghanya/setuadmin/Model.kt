package com.aghanya.setuadmin

import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

val IST: ZoneId = ZoneId.of("Asia/Kolkata")
fun istDay(ms: Long = System.currentTimeMillis()): String = Instant.ofEpochMilli(ms).atZone(IST).toLocalDate().toString()
fun dateText(ms: Long): String = if (ms <= 0) "—" else Instant.ofEpochMilli(ms).atZone(IST).format(DateTimeFormatter.ofPattern("d MMM yyyy", Locale.ENGLISH))
fun dateTimeText(ms: Long): String = if (ms <= 0) "—" else Instant.ofEpochMilli(ms).atZone(IST).format(DateTimeFormatter.ofPattern("d MMM, h:mm a", Locale.ENGLISH))

/** "just now", "5 min ago", "3 h ago", "2 days ago" */
fun ago(ms: Long): String {
    if (ms <= 0) return "never"
    val m = (System.currentTimeMillis() - ms) / 60000
    return when {
        m < 2 -> "just now"
        m < 60 -> "$m min ago"
        m < 48 * 60 -> "${m / 60} h ago"
        else -> "${m / 1440} days ago"
    }
}

enum class State(val label: String, val tone: Tone) {
    Active("Active", Tone.Success), Trial("Trial", Tone.Primary), Expiring("Expiring", Tone.Warning),
    Expired("Expired", Tone.Danger), Suspended("Suspended", Tone.Danger), Lifetime("Lifetime", Tone.Success)
}

/** One client (a hotel / restaurant / shop) as the cloud registry lists it. */
class Client(val o: JSONObject) {
    val code: String = o.optString("code")
    val name: String = o.optString("name").ifEmpty { code }
    val owner: String = o.optString("owner")
    val phone: String = o.optString("phone")
    val email: String = o.optString("email")
    val status: String = o.optString("status")
    val plan: String = o.optString("plan")
    val btype: String = o.optString("btype")
    val tier: String = o.optString("tier")
    val version: String = o.optString("appv")
    val iid: String = o.optString("iid")
    val offline: Boolean = o.optInt("offmode", 0) == 1 || o.optString("offmode") == "1"
    val lic: String = o.optString("lic")
    val seen: Long = o.optLong("seen", 0)
    val created: Long = o.optLong("created", 0)
    val errs: Int = o.optInt("errs", 0)
    val tickets: Int = o.optInt("tickets", 0)
    val lastBill: String = o.optString("lastbill")
    private val bdays: JSONObject = runCatching { JSONObject(o.optString("bdays").ifEmpty { "{}" }) }.getOrDefault(JSONObject())

    val lifetime: Boolean get() = lic == "lifetime"
    /** When the plan ends: the cloud's paid-until, or the licence date of an offline hotel. */
    /** When the plan ends: the plan key / licence date (lic) when known, else the cloud's paid-until. */
    val until: Long get() = if (lic.isNotEmpty() && !lifetime) runCatching { Instant.parse(lic).toEpochMilli() }.getOrElse { runCatching { LocalDate.parse(lic.take(10)).atTime(12, 0).atZone(IST).toInstant().toEpochMilli() }.getOrDefault(o.optLong("paid_until", 0)) }
        else o.optLong("paid_until", 0)
    /** Whole days left, rounded up (a 7-day trial shows 7 on its first day); negative once it has ended. */
    val daysLeft: Long get() = (until - System.currentTimeMillis()).let { if (it >= 0) (it + DAY - 1) / DAY else -((-it + DAY - 1) / DAY) }

    val state: State get() = when {
        status == "suspended" -> State.Suspended
        lifetime -> State.Lifetime
        until in 1 until System.currentTimeMillis() -> State.Expired
        status == "trial" -> State.Trial
        until > 0 && daysLeft < 15 -> State.Expiring
        else -> State.Active
    }

    fun billsOn(day: String) = bdays.optInt(day, 0)
    val billsToday: Int get() = billsOn(istDay())
    val bills7: Int get() = (0..6).sumOf { billsOn(istDay(System.currentTimeMillis() - it * DAY)) }
    fun last7(): List<Int> = (6 downTo 0).map { billsOn(istDay(System.currentTimeMillis() - it * DAY)) }

    /** The counter PC talked to the cloud in the last 15 minutes. */
    val online: Boolean get() = !offline && seen > 0 && System.currentTimeMillis() - seen < 15 * 60000
    val stale: Boolean get() = !offline && (seen == 0L || System.currentTimeMillis() - seen > 48 * 3_600_000L)
    val idleDays: Long? get() = runCatching { java.time.temporal.ChronoUnit.DAYS.between(LocalDate.parse(lastBill), LocalDate.now(IST)) }.getOrNull()

    val typeLabel: String get() = when (btype) {
        "restaurant" -> "Restaurant"; "cafe" -> "Cafe / QSR"; "hotel" -> "Hotel"; "cloudkitchen" -> "Cloud kitchen"; else -> btype.ifEmpty { "Business" }
    }
}

val Editions = listOf("retail" to "Retail", "restaurant" to "Restaurant", "hotel" to "Hotel")

/** HoReCa One plan features, in the licence order (never reorder). */
val PlanFeatures = listOf(
    "whatsapp" to "WhatsApp bills, KOT and reports", "qr" to "QR table ordering", "tokens" to "Token numbers and token TV",
    "inventory" to "Stock, recipes, suppliers and purchase", "online" to "Zomato / Swiggy orders", "bookings" to "Bookings",
    "staff" to "Staff and salary", "outlets" to "Multi-outlet view", "accounts" to "Income and expenses",
    "banquet" to "Banquet halls and events", "loyalty" to "Loyalty points", "kitchen" to "Kitchen display and kitchen stations",
    "tally" to "Tally and e-invoice export", "phone" to "Phone app and owner app from anywhere", "agents" to "Travel agent commission",
)

/** Plan key length in days ("0" = lifetime) */
val PlanLengths = listOf("30" to "1 mo", "90" to "3 mo", "180" to "6 mo", "365" to "1 yr", "0" to "Life")

val LicPlans = listOf("1m" to "1 month", "3m" to "3 months", "6m" to "6 months", "1y" to "1 year", "life" to "Lifetime")
