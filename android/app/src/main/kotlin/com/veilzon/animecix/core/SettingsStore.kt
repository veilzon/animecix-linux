package com.veilzon.animecix.core

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

/**
 * Masaüstündeki tüm ayarların Android karşılığı. Şema, varsayılanlar ve
 * doğrulama Rust çekirdeğindeki `settings` modüllerinde tutulur; bu nesne
 * yalnızca JSON kaydını SharedPreferences'a yazar ve Kotlin'e okur.
 */
object SettingsStore {
    private const val PREFS = "animecix_settings"
    private const val KEY = "json"

    private var prefs: SharedPreferences? = null
    private var values: JSONObject = JSONObject()
    private var schemaCache: JSONObject? = null

    var revision by mutableIntStateOf(0)
        private set

    /** Yalnızca görünümü etkileyen ayarlar değiştiğinde artar. */
    var appearanceRevision by mutableIntStateOf(0)
        private set

    private val appearanceKeys = setOf("app_theme", "theme_palette", "text_scale")

    fun init(context: Context) {
        if (prefs != null) return
        val p = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs = p
        val raw = p.getString(KEY, null)
        val normalized =
            if (raw.isNullOrBlank()) {
                call(NativeCore.settingsDefaultsJson())
            } else {
                call(NativeCore.settingsNormalizeJson(raw))
            }
        values = normalized ?: JSONObject()
        persist()
        revision++
        appearanceRevision++
    }

    private fun envelope(raw: String): Result<JSONObject> =
        runCatching {
            val o = JSONObject(raw)
            if (!o.optBoolean("ok", false)) {
                throw IllegalStateException(
                    o.optString("error").ifBlank { "Ayarlar yüklenemedi" }
                )
            }
            o.optJSONObject("data") ?: JSONObject()
        }

    private fun call(raw: String): JSONObject? = envelope(raw).getOrNull()

    private fun persist() {
        prefs?.edit()?.putString(KEY, values.toString())?.apply()
    }

    /** Rust tarafından üretilmiş gruplanmış ayar şeması. */
    fun schema(): JSONObject {
        schemaCache?.let { return it }
        val loaded =
            envelope(NativeCore.settingsSchemaJson())
                .getOrElse { JSONObject().put("groups", org.json.JSONArray()) }
        schemaCache = loaded
        return loaded
    }

    private fun rawValue(key: String): Any? {
        // Compose'un bu değeri okuduğunu kaydetmesi için revision'a dokun.
        val currentRevision = revision
        if (currentRevision < 0) return null
        if (!values.has(key) || values.isNull(key)) return null
        return values.opt(key)
    }

    fun getBool(key: String, default: Boolean = false): Boolean =
        when (val v = rawValue(key)) {
            is Boolean -> v
            is String -> v.equals("true", ignoreCase = true)
            is Number -> v.toInt() != 0
            else -> default
        }

    fun getString(key: String, default: String = ""): String =
        when (val v = rawValue(key)) {
            null, JSONObject.NULL -> default
            is String -> v
            else -> v.toString()
        }

    fun getInt(key: String, default: Int = 0): Int =
        when (val v = rawValue(key)) {
            is Number -> v.toInt()
            is String -> v.trim().toIntOrNull() ?: default
            else -> default
        }

    fun getFloat(key: String, default: Float = 0f): Float =
        when (val v = rawValue(key)) {
            is Number -> v.toFloat()
            is String -> v.trim().toFloatOrNull() ?: default
            else -> default
        }

    fun getDouble(key: String, default: Double = 0.0): Double =
        when (val v = rawValue(key)) {
            is Number -> v.toDouble()
            is String -> v.trim().toDoubleOrNull() ?: default
            else -> default
        }

    /** Değeri Rust doğrulamasından geçirip kaydeder. */
    fun update(key: String, value: Any?): Boolean {
        val encoded =
            when (value) {
                null -> "null"
                is Boolean -> value.toString()
                is Number -> value.toString()
                is JSONObject -> value.toString()
                else -> JSONObject.quote(value.toString())
            }
        val updated =
            envelope(NativeCore.settingsUpdateJson(values.toString(), key, encoded))
                .getOrNull() ?: return false
        values = updated
        persist()
        revision++
        if (key in appearanceKeys) appearanceRevision++
        return true
    }

    fun resetAll() {
        val defaults = call(NativeCore.settingsDefaultsJson()) ?: return
        values = defaults
        persist()
        revision++
        appearanceRevision++
    }
}
