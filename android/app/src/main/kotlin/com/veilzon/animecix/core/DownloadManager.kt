package com.veilzon.animecix.core

import android.content.Context
import android.content.SharedPreferences
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.Call
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject

enum class DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
}

data class DownloadItem(
    val id: String,
    val title: Title,
    val episode: Episode,
    val url: String,
    val referer: String?,
    val quality: String,
    val fileName: String,
    val totalBytes: Long,
    val bytes: Long,
    val status: DownloadStatus,
    val error: String?,
    val createdAt: Long,
) {
    val fraction: Float
        get() =
            if (totalBytes > 0L) {
                (bytes.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f)
            } else {
                0f
            }
}

/**
 * Uygulama içi indirme yöneticisi: AnimeciX MP4 ve VeilzonSubs MKV dosyalarını
 * Range destekli indirir, duraklat/devam ettirir ve cihazda kalıcı tutar.
 */
object DownloadManager {
    const val WIFI_WAIT_ERROR = "Wi-Fi bağlantısı bekleniyor"
    private const val PREFS = "animecix_downloads"
    private const val KEY = "items"
    private const val UA =
        "Mozilla/5.0 (Linux; Android 14; SM-S921B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

    private val lock = Any()
    private val items = LinkedHashMap<String, DownloadItem>()
    private val jobs = ConcurrentHashMap<String, Job>()
    private val calls = ConcurrentHashMap<String, Call>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val mainHandler = Handler(Looper.getMainLooper())
    private val http =
        OkHttpClient.Builder()
            .followRedirects(true)
            .followSslRedirects(true)
            .connectTimeout(20, TimeUnit.SECONDS)
            .readTimeout(60, TimeUnit.SECONDS)
            .build()

    private var prefs: SharedPreferences? = null
    private var appContext: Context? = null

    var revision by mutableIntStateOf(0)
        private set

    private fun isWifiConnected(context: Context): Boolean {
        val cm =
            context.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE)
                as? ConnectivityManager ?: return true
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }

    private fun resumeWifiWaiting(context: Context) {
        if (!SettingsStore.getBool("wifi_only_downloads", false)) return
        if (!isWifiConnected(context)) return
        val waiting =
            synchronized(lock) {
                items.values
                    .filter {
                        it.status == DownloadStatus.Paused && it.error == WIFI_WAIT_ERROR
                    }
                    .map { it.id }
            }
        waiting.forEach { resume(context, it) }
    }

    private fun pauseForWifiLoss(context: Context) {
        if (!SettingsStore.getBool("wifi_only_downloads", false)) return
        if (isWifiConnected(context)) return
        val active =
            synchronized(lock) {
                items.values
                    .filter {
                        it.status == DownloadStatus.Downloading ||
                            it.status == DownloadStatus.Queued
                    }
                    .map { it.id }
            }
        active.forEach { id ->
            calls.remove(id)?.cancel()
            jobs.remove(id)?.cancel()
            update(id) {
                it.copy(status = DownloadStatus.Paused, error = WIFI_WAIT_ERROR)
            }
        }
        if (active.isNotEmpty()) persist()
    }

    private fun registerWifiCallback(context: Context) {
        val app = context.applicationContext
        val cm = app.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        val request =
            NetworkRequest.Builder()
                .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                .build()
        runCatching {
            cm.registerNetworkCallback(
                request,
                object : ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: Network) {
                        resumeWifiWaiting(app)
                    }

                    override fun onLost(network: Network) {
                        pauseForWifiLoss(app)
                    }
                },
            )
        }
    }

    fun init(context: Context) {
        if (appContext != null) return
        val app = context.applicationContext
        appContext = app
        val p = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs = p
        synchronized(lock) {
            items.clear()
            val raw = p.getString(KEY, null)
            if (raw != null) {
                runCatching {
                    val arr = JSONArray(raw)
                    for (i in 0 until arr.length()) {
                        val o = arr.optJSONObject(i) ?: continue
                        val title = titleFromJson(o.optJSONObject("title")) ?: continue
                        val season = o.optInt("season", 1)
                        val episode = o.optInt("episode", 0)
                        if (title.id == 0L || episode <= 0) continue
                        val statusName = o.optString("status", DownloadStatus.Paused.name)
                        var status =
                            runCatching { DownloadStatus.valueOf(statusName) }
                                .getOrDefault(DownloadStatus.Paused)
                        if (status == DownloadStatus.Downloading || status == DownloadStatus.Queued) {
                            status = DownloadStatus.Paused
                        }
                        val item =
                            DownloadItem(
                                id = o.optString("id"),
                                title = title,
                                episode =
                                    Episode(
                                        season = season,
                                        episode = episode,
                                        name = o.optString("episodeName", ""),
                                        thumbnail =
                                            if (o.isNull("episodeThumb")) null
                                            else o.optString("episodeThumb"),
                                    ),
                                url = o.optString("url", ""),
                                referer =
                                    if (o.isNull("referer")) null else o.optString("referer"),
                                quality = o.optString("quality", ""),
                                fileName = o.optString("fileName", ""),
                                totalBytes = o.optLong("totalBytes", 0L),
                                bytes = o.optLong("bytes", 0L),
                                status = status,
                                error = if (o.isNull("error")) null else o.optString("error"),
                                createdAt = o.optLong("createdAt", 0L),
                            )
                        if (item.id.isNotEmpty() && item.url.isNotEmpty()) {
                            items[item.id] = item
                        }
                    }
                }
            }
        }
        bump()
        registerWifiCallback(app)
    }

    private fun bump() {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            revision++
        } else {
            mainHandler.post { revision++ }
        }
    }

    private inline fun update(id: String, transform: (DownloadItem) -> DownloadItem) {
        val changed =
            synchronized(lock) {
                val cur = items[id] ?: return@synchronized false
                items[id] = transform(cur)
                true
            }
        if (changed) bump()
    }

    private fun persist() {
        val p = prefs ?: return
        val snapshot = synchronized(lock) { items.values.toList() }
        val arr = JSONArray()
        snapshot.forEach { item ->
            arr.put(
                JSONObject().apply {
                    put("id", item.id)
                    put("title", titleToJson(item.title))
                    put("season", item.episode.season)
                    put("episode", item.episode.episode)
                    put("episodeName", item.episode.name)
                    put("episodeThumb", item.episode.thumbnail ?: JSONObject.NULL)
                    put("url", item.url)
                    put("referer", item.referer ?: JSONObject.NULL)
                    put("quality", item.quality)
                    put("fileName", item.fileName)
                    put("totalBytes", item.totalBytes)
                    put("bytes", item.bytes)
                    put("status", item.status.name)
                    put("error", item.error ?: JSONObject.NULL)
                    put("createdAt", item.createdAt)
                }
            )
        }
        p.edit().putString(KEY, arr.toString()).apply()
    }

    fun items(): List<DownloadItem> =
        synchronized(lock) { items.values.sortedByDescending { it.createdAt } }

    fun itemForEpisode(titleId: Long, season: Int, episode: Int): DownloadItem? =
        synchronized(lock) {
            items.values
                .filter {
                    it.title.id == titleId &&
                        it.episode.season == season &&
                        it.episode.episode == episode
                }
                .maxByOrNull { it.createdAt }
        }

    fun fileFor(context: Context, item: DownloadItem): File {
        val dir = File(context.applicationContext.filesDir, "downloads").apply { mkdirs() }
        return File(dir, item.fileName)
    }

    fun completedFileFor(
        context: Context,
        titleId: Long,
        season: Int,
        episode: Int,
    ): File? {
        val item = itemForEpisode(titleId, season, episode) ?: return null
        if (item.status != DownloadStatus.Completed) return null
        val file = fileFor(context, item)
        return file.takeIf { it.exists() && it.length() > 0L }
    }

    fun completedFileFor(context: Context, item: DownloadItem): File? {
        if (item.status != DownloadStatus.Completed) return null
        val file = fileFor(context, item)
        return file.takeIf { it.exists() && it.length() > 0L }
    }

    private fun safeName(raw: String): String =
        raw.map { c -> if (c.isLetterOrDigit() || c == '-' || c == '_') c else '_' }
            .joinToString("")
            .take(40)
            .ifEmpty { "video" }

    fun enqueue(
        context: Context,
        title: Title,
        episode: Episode,
        video: ResolvedVideo,
    ): String? {
        init(context)
        val ctx = context.applicationContext
        val existing = itemForEpisode(title.id, episode.season, episode.episode)
        if (existing != null) {
            if (existing.url == video.url) {
                when (existing.status) {
                    DownloadStatus.Completed,
                    DownloadStatus.Downloading,
                    DownloadStatus.Queued -> return existing.id
                    DownloadStatus.Paused,
                    DownloadStatus.Failed -> {
                        resume(ctx, existing.id)
                        return existing.id
                    }
                }
            } else {
                remove(ctx, existing.id)
            }
        }
        val urlPath = video.url.substringBefore('?').lowercase()
        val ext = if (urlPath.endsWith(".mkv")) "mkv" else "mp4"
        val qualityTag = safeName(video.quality.ifBlank { "video" })
        val fileName = "dl_${title.id}_s${episode.season}_e${episode.episode}_$qualityTag.$ext"
        val id = "dl_${title.id}_${episode.season}_${episode.episode}_${System.nanoTime()}"
        val item =
            DownloadItem(
                id = id,
                title = title,
                episode = episode,
                url = video.url,
                referer = video.referer,
                quality = video.quality,
                fileName = fileName,
                totalBytes = 0L,
                bytes = 0L,
                status = DownloadStatus.Queued,
                error = null,
                createdAt = System.currentTimeMillis(),
            )
        synchronized(lock) { items[id] = item }
        bump()
        persist()
        start(id)
        return id
    }

    fun pause(id: String) {
        calls.remove(id)?.cancel()
        jobs.remove(id)?.cancel()
        update(id) { it.copy(status = DownloadStatus.Paused) }
        persist()
    }

    fun resume(context: Context, id: String) {
        init(context)
        val item = synchronized(lock) { items[id] } ?: return
        if (item.status == DownloadStatus.Completed) return
        update(id) { it.copy(status = DownloadStatus.Queued, error = null) }
        persist()
        start(id)
    }

    fun retry(context: Context, id: String) = resume(context, id)

    fun remove(context: Context, id: String) {
        init(context)
        calls.remove(id)?.cancel()
        jobs.remove(id)?.cancel()
        val item = synchronized(lock) { items.remove(id) }
        if (item != null) {
            runCatching {
                val file = fileFor(context, item)
                val part = File(file.parentFile, file.name + ".part")
                if (file.exists()) file.delete()
                if (part.exists()) part.delete()
            }
        }
        bump()
        persist()
    }

    fun cancel(id: String) {
        calls.remove(id)?.cancel()
        jobs.remove(id)?.cancel()
        update(id) { it.copy(status = DownloadStatus.Paused) }
        persist()
    }

    private fun start(id: String) {
        val ctx = appContext ?: return
        val item = synchronized(lock) { items[id] } ?: return
        if (jobs[id]?.isActive == true) return
        if (SettingsStore.getBool("wifi_only_downloads", false) && !isWifiConnected(ctx)) {
            update(id) {
                it.copy(status = DownloadStatus.Paused, error = WIFI_WAIT_ERROR)
            }
            persist()
            return
        }
        val job =
            scope.launch(start = CoroutineStart.LAZY) {
                var call: Call? = null
                try {
                    val finalFile = fileFor(ctx, item)
                    finalFile.parentFile?.mkdirs()
                    val part = File(finalFile.parentFile, finalFile.name + ".part")
                    var existing = if (part.exists()) part.length() else 0L
                    val builder =
                        Request.Builder().url(item.url).header("User-Agent", UA)
                    item.referer
                        ?.takeIf { it.isNotBlank() }
                        ?.let { builder.header("Referer", it) }
                    if (existing > 0L) {
                        builder.header("Range", "bytes=$existing-")
                    }
                    val httpCall = http.newCall(builder.build())
                    call = httpCall
                    calls[id] = httpCall
                    httpCall.execute().use { resp ->
                        if (!resp.isSuccessful) {
                            throw IOException("HTTP ${resp.code}")
                        }
                        val body = resp.body ?: throw IOException("Boş yanıt")
                        val append = resp.code == 206 && existing > 0L
                        if (!append) existing = 0L
                        val contentLength = body.contentLength().takeIf { it > 0L } ?: 0L
                        val total =
                            if (contentLength > 0L) existing + contentLength else item.totalBytes
                        var downloaded = existing
                        update(id) {
                            it.copy(
                                bytes = downloaded,
                                totalBytes = total,
                                status = DownloadStatus.Downloading,
                                error = null,
                            )
                        }
                        persist()
                        body.byteStream().use { input ->
                            FileOutputStream(part, append).use { output ->
                                val buf = ByteArray(64 * 1024)
                                var lastBump = 0L
                                var lastPersist = 0L
                                while (isActive) {
                                    val n = input.read(buf)
                                    if (n < 0) break
                                    output.write(buf, 0, n)
                                    downloaded += n
                                    val now = SystemClock.elapsedRealtime()
                                    if (now - lastBump >= 300L) {
                                        lastBump = now
                                        update(id) {
                                            it.copy(
                                                bytes = downloaded,
                                                totalBytes =
                                                    if (total > 0L) total else it.totalBytes,
                                                status = DownloadStatus.Downloading,
                                            )
                                        }
                                    }
                                    if (now - lastPersist >= 2000L) {
                                        lastPersist = now
                                        update(id) { it.copy(bytes = downloaded) }
                                        persist()
                                    }
                                }
                                output.flush()
                            }
                        }
                        if (!isActive || httpCall.isCanceled()) {
                            update(id) {
                                it.copy(bytes = downloaded, status = DownloadStatus.Paused)
                            }
                            persist()
                            return@launch
                        }
                        if (finalFile.exists()) finalFile.delete()
                        if (!part.renameTo(finalFile)) {
                            part.copyTo(finalFile, overwrite = true)
                            part.delete()
                        }
                        val finalTotal = if (total > 0L) total else downloaded
                        update(id) {
                            it.copy(
                                bytes = finalTotal,
                                totalBytes = finalTotal,
                                status = DownloadStatus.Completed,
                                error = null,
                            )
                        }
                        persist()
                    }
                } catch (t: Throwable) {
                    val cancelled =
                        t is CancellationException ||
                            call?.isCanceled() == true ||
                            !isActive
                    val wifiWait =
                        !cancelled &&
                            SettingsStore.getBool("wifi_only_downloads", false) &&
                            !isWifiConnected(ctx)
                    update(id) {
                        it.copy(
                            status =
                                when {
                                    cancelled || wifiWait -> DownloadStatus.Paused
                                    else -> DownloadStatus.Failed
                                },
                            error =
                                when {
                                    cancelled -> null
                                    wifiWait -> WIFI_WAIT_ERROR
                                    else -> (t.message ?: "İndirme hatası")
                                },
                        )
                    }
                    persist()
                } finally {
                    calls.remove(id)
                    jobs.remove(id)
                }
            }
        jobs[id] = job
        job.start()
    }
}
