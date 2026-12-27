package com.veilzon.animecix.core

import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

/** QR ile eşleştirilen masaüstü bilgisayarın bağlantı bilgileri. */
object SyncStore {
    private const val PREFS = "animecix_sync"
    private const val KEY_HOST = "host"
    private const val KEY_PORT = "port"
    private const val KEY_SECRET = "key"
    private const val KEY_NAME = "name"
    private const val KEY_LAST_SYNC = "last_sync"
    private const val KEY_LAST_STATUS = "last_status"
    private const val KEY_LAST_ERROR = "last_error"

    private var prefs: SharedPreferences? = null
    private val mainHandler = Handler(Looper.getMainLooper())

    @Volatile private var host = ""
    @Volatile private var port = 0
    @Volatile private var secret = ""
    @Volatile private var desktopName = ""
    @Volatile private var lastSyncAtValue = 0L
    @Volatile private var lastStatusValue = ""
    @Volatile private var lastErrorValue = ""

    var revision by mutableIntStateOf(0)
        private set

    fun init(context: Context) {
        if (prefs != null) return
        val p = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs = p
        host = p.getString(KEY_HOST, "") ?: ""
        port = p.getInt(KEY_PORT, 0)
        secret = p.getString(KEY_SECRET, "") ?: ""
        desktopName = p.getString(KEY_NAME, "") ?: ""
        lastSyncAtValue = p.getLong(KEY_LAST_SYNC, 0L)
        lastStatusValue = p.getString(KEY_LAST_STATUS, "") ?: ""
        lastErrorValue = p.getString(KEY_LAST_ERROR, "") ?: ""
    }

    private fun bump() {
        if (Looper.myLooper() == Looper.getMainLooper()) revision++
        else mainHandler.post { revision++ }
    }

    fun isPaired(): Boolean =
        prefs != null && host.isNotBlank() && port in 1..65535 && secret.length >= 8

    fun host(): String = host
    fun port(): Int = port
    fun secret(): String = secret
    fun name(): String = desktopName.ifBlank { "Masaüstü" }
    fun lastSyncAt(): Long = lastSyncAtValue
    fun lastStatus(): String = lastStatusValue
    fun lastError(): String = lastErrorValue

    /** Masaüstü QR içeriğini çözüp eşleştirmeyi kaydeder. */
    fun pair(payload: String): Result<Unit> =
        runCatching {
            val raw = payload.trim().removePrefix("animecix-sync:").trim()
            val o = JSONObject(raw)
            val h = o.optString("host", "").trim()
            val p = o.optInt("port", 0)
            val k = o.optString("key", "").trim()
            val n = o.optString("name", "").trim()
            if (h.isEmpty() || p !in 1..65535 || k.length < 8) {
                throw IllegalArgumentException("Bu QR kod eşitleme için geçerli değil.")
            }
            val pref = prefs ?: throw IllegalStateException("Eşitleme başlatılamadı")
            host = h
            port = p
            secret = k
            desktopName = n
            lastSyncAtValue = 0L
            lastStatusValue = "Bağlanıyor…"
            lastErrorValue = ""
            pref.edit()
                .putString(KEY_HOST, host)
                .putInt(KEY_PORT, port)
                .putString(KEY_SECRET, secret)
                .putString(KEY_NAME, desktopName)
                .putLong(KEY_LAST_SYNC, 0L)
                .putString(KEY_LAST_STATUS, lastStatusValue)
                .putString(KEY_LAST_ERROR, "")
                .apply()
            bump()
        }

    fun unpair() {
        val pref = prefs ?: return
        host = ""
        port = 0
        secret = ""
        desktopName = ""
        lastSyncAtValue = 0L
        lastStatusValue = ""
        lastErrorValue = ""
        pref.edit().clear().apply()
        bump()
    }

    fun markSynced(ok: Boolean, error: String?) {
        val pref = prefs ?: return
        lastStatusValue = if (ok) "Eşitlendi" else "Bağlantı bekleniyor"
        lastErrorValue = error.orEmpty()
        if (ok) lastSyncAtValue = System.currentTimeMillis()
        pref.edit()
            .putLong(KEY_LAST_SYNC, lastSyncAtValue)
            .putString(KEY_LAST_STATUS, lastStatusValue)
            .putString(KEY_LAST_ERROR, lastErrorValue)
            .apply()
        bump()
    }
}
