package com.veilzon.animecix.core

import android.content.Context
import java.io.IOException
import java.util.concurrent.TimeUnit
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject

/**
 * Masaüstü arka plan servisiyle çift yönlü veri eşitleme.
 * Telefon her turda kendi geçmiş/kitaplık verisini gönderir, masaüstünün
 * birleştirdiği güncel kopyayı alır. Sunucu erişilemezse sessizce tekrar dener.
 */
object SyncEngine {
    private val client =
        OkHttpClient.Builder()
            .connectTimeout(2, TimeUnit.SECONDS)
            .readTimeout(4, TimeUnit.SECONDS)
            .writeTimeout(4, TimeUnit.SECONDS)
            .retryOnConnectionFailure(false)
            .build()

    private fun snapshot(): JSONObject =
        JSONObject().apply {
            put("watch", WatchStore.exportSync())
            put("library", LibraryStore.exportSync())
            put("playing", PlaybackPresence.current() ?: JSONObject.NULL)
        }

    private val syncLock = Any()

    fun syncOnce(context: Context): Boolean {
        synchronized(syncLock) {
            SyncStore.init(context)
            WatchStore.init(context)
            LibraryStore.init(context)
            if (!SyncStore.isPaired()) return false
            try {
                val body =
                    snapshot()
                        .toString()
                        .toRequestBody("application/json; charset=utf-8".toMediaType())
                val request =
                    Request.Builder()
                        .url("http://${SyncStore.host()}:${SyncStore.port()}/sync")
                        .header("X-Sync-Key", SyncStore.secret())
                        .post(body)
                        .build()
                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) {
                        throw IOException("HTTP ${response.code}")
                    }
                    val text = response.body?.string().orEmpty()
                    val merged = JSONObject(text)
                    merged.optJSONObject("watch")?.let { WatchStore.applySync(it) }
                    merged.optJSONObject("library")?.let { LibraryStore.applySync(it) }
                    SyncStore.markSynced(true, null)
                    return true
                }
            } catch (t: Throwable) {
                SyncStore.markSynced(false, t.message ?: "Bağlantı kurulamadı")
                return false
            }
        }
        return false
    }
}
