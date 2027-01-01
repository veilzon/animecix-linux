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
import java.io.RandomAccessFile
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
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
    val skip: SkipPlan? = null,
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
    private const val MAX_CONNECTIONS = 16
    private const val MIN_SEGMENT_BYTES = 1024L * 1024L

    private data class Segment(val start: Long, val end: Long, var done: Long = 0L) {
        val length: Long
            get() = end - start
    }

    private data class SegmentMeta(val total: Long, val segments: List<Segment>)

    private data class DownloadProbe(val total: Long, val rangeSupported: Boolean)

    private val lock = Any()
    private val items = LinkedHashMap<String, DownloadItem>()
    private val jobs = ConcurrentHashMap<String, Job>()
    private val calls = ConcurrentHashMap<String, MutableSet<Call>>()
    private val cancelRequested = ConcurrentHashMap.newKeySet<String>()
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
            cancelActive(id)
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
                                skip = parseSkipPlanJson(o.optJSONObject("skip")),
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
                    put("skip", item.skip?.let { skipPlanToJson(it) } ?: JSONObject.NULL)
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
        fetchSkipPlan(id, title, episode, video.embed)
        return id
    }

    /** Intro/outro ve açılış/kapanış şarkı verisini indirmeyle birlikte kaydeder. */
    private fun fetchSkipPlan(id: String, title: Title, episode: Episode, embed: String?) {
        scope.launch {
            val plan =
                runCatching { CatalogRepository.skipPlan(title, episode, embed).getOrNull() }
                    .getOrNull()
            if (plan != null && plan.hasContent) {
                update(id) { it.copy(skip = plan) }
                persist()
            }
        }
    }

    fun pause(id: String) {
        cancelActive(id)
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
        cancelActive(id)
        val item = synchronized(lock) { items.remove(id) }
        if (item != null) {
            runCatching {
                val file = fileFor(context, item)
                val part = File(file.parentFile, file.name + ".part")
                val meta = File(file.parentFile, file.name + ".part.json")
                if (file.exists()) file.delete()
                if (part.exists()) part.delete()
                if (meta.exists()) meta.delete()
            }
        }
        cancelRequested.remove(id)
        bump()
        persist()
    }

    fun cancel(id: String) {
        cancelActive(id)
        update(id) { it.copy(status = DownloadStatus.Paused) }
        persist()
    }

    private fun registerCall(id: String, call: Call) {
        calls.computeIfAbsent(id) { ConcurrentHashMap.newKeySet() }.add(call)
    }

    private fun unregisterCall(id: String, call: Call) {
        val set = calls[id] ?: return
        set.remove(call)
        if (set.isEmpty()) calls.remove(id, set)
    }

    private fun cancelCalls(id: String) {
        calls.remove(id)?.forEach { call -> runCatching { call.cancel() } }
    }

    private fun cancelActive(id: String) {
        cancelRequested.add(id)
        jobs.remove(id)?.cancel()
        cancelCalls(id)
    }

    private fun requestBuilder(item: DownloadItem): Request.Builder {
        val builder = Request.Builder().url(item.url).header("User-Agent", UA)
        item.referer
            ?.takeIf { it.isNotBlank() }
            ?.let { builder.header("Referer", it) }
        return builder
    }

    private fun parseContentRangeTotal(value: String?): Long? {
        val raw = value?.trim().orEmpty()
        val slash = raw.lastIndexOf('/')
        if (slash < 0) return null
        val total = raw.substring(slash + 1).trim().toLongOrNull() ?: return null
        return total.takeIf { it > 0L }
    }

    private fun probeDownload(id: String, item: DownloadItem): DownloadProbe {
        val call =
            http.newCall(
                requestBuilder(item).header("Range", "bytes=0-0").build()
            )
        registerCall(id, call)
        try {
            call.execute().use { resp ->
                if (resp.code == 206) {
                    val total = parseContentRangeTotal(resp.header("Content-Range"))
                    if (total != null) return DownloadProbe(total, true)
                    return DownloadProbe(0L, false)
                }
                if (resp.code == 200) {
                    val length = resp.body?.contentLength() ?: -1L
                    return DownloadProbe(if (length > 0L) length else 0L, false)
                }
                if (!resp.isSuccessful) throw IOException("HTTP ${resp.code}")
                return DownloadProbe(0L, false)
            }
        } finally {
            unregisterCall(id, call)
        }
    }

    private fun splitSegments(total: Long, wanted: Int): List<Segment> {
        if (total <= 0L) return emptyList()
        val maxBySize =
            ((total + MIN_SEGMENT_BYTES - 1L) / MIN_SEGMENT_BYTES)
                .toInt()
                .coerceAtLeast(1)
        val count = minOf(wanted.coerceAtLeast(1), maxBySize, MAX_CONNECTIONS)
        val base = total / count
        val rem = total % count
        val out = ArrayList<Segment>(count)
        var cursor = 0L
        for (i in 0 until count) {
            val len = base + if (i < rem) 1L else 0L
            if (len <= 0L) continue
            out.add(Segment(cursor, cursor + len))
            cursor += len
        }
        return out
    }

    private fun applyExistingPrefix(segments: List<Segment>, existing: Long) {
        segments.forEach { seg ->
            seg.done = (existing - seg.start).coerceIn(0L, seg.length)
        }
    }

    private fun segmentDone(segments: List<Segment>, lock: Any): Long =
        synchronized(lock) { segments.sumOf { it.done } }

    private fun saveSegments(
        metaFile: File,
        total: Long,
        segments: List<Segment>,
        lock: Any,
    ) {
        val payload =
            synchronized(lock) {
                val arr = JSONArray()
                segments.forEach { seg ->
                    arr.put(
                        JSONObject().apply {
                            put("start", seg.start)
                            put("end", seg.end)
                            put("done", seg.done)
                        }
                    )
                }
                JSONObject().apply {
                    put("total", total)
                    put("segments", arr)
                }.toString()
            }
        runCatching {
            metaFile.parentFile?.mkdirs()
            val tmp = File(metaFile.parentFile, metaFile.name + ".tmp")
            tmp.writeText(payload)
            if (metaFile.exists()) metaFile.delete()
            if (!tmp.renameTo(metaFile)) {
                tmp.copyTo(metaFile, overwrite = true)
                tmp.delete()
            }
        }
    }

    private fun loadSegments(metaFile: File): SegmentMeta? {
        if (!metaFile.exists()) return null
        return try {
            val obj = JSONObject(metaFile.readText())
            val total = obj.optLong("total", 0L)
            if (total <= 0L) return null
            val arr = obj.optJSONArray("segments") ?: return null
            if (arr.length() == 0) return null
            val out = ArrayList<Segment>(arr.length())
            var cursor = 0L
            for (i in 0 until arr.length()) {
                val segObj = arr.optJSONObject(i) ?: return null
                val start = segObj.optLong("start", -1L)
                val end = segObj.optLong("end", -1L)
                val done = segObj.optLong("done", 0L)
                if (start != cursor || end <= start || end > total) return null
                out.add(Segment(start, end, done.coerceIn(0L, end - start)))
                cursor = end
            }
            if (cursor != total) return null
            SegmentMeta(total, out)
        } catch (_: Throwable) {
            null
        }
    }

    private suspend fun downloadSegment(
        id: String,
        item: DownloadItem,
        part: File,
        metaFile: File,
        plan: SegmentMeta,
        seg: Segment,
        lock: Any,
        lastUiAt: AtomicLong,
        lastPersistAt: AtomicLong,
    ) {
        val alreadyDone = synchronized(lock) { seg.done }
        if (alreadyDone >= seg.length) return
        val offset = seg.start + alreadyDone
        val rangeEnd = seg.end - 1L
        val call =
            http.newCall(
                requestBuilder(item).header("Range", "bytes=$offset-$rangeEnd").build()
            )
        registerCall(id, call)
        try {
            call.execute().use { resp ->
                if (resp.code != 206) throw IOException("HTTP ${resp.code}")
                val body = resp.body ?: throw IOException("Boş yanıt")
                var written = alreadyDone
                RandomAccessFile(part, "rw").use { raf ->
                    raf.seek(offset)
                    body.byteStream().use { input ->
                        val buf = ByteArray(64 * 1024)
                        while (currentCoroutineContext().isActive) {
                            val n = input.read(buf)
                            if (n < 0) break
                            val remaining = seg.length - written
                            if (remaining <= 0L) break
                            val toWrite = minOf(n.toLong(), remaining).toInt()
                            if (toWrite > 0) {
                                raf.write(buf, 0, toWrite)
                                written += toWrite
                            }
                            if (written >= seg.length) break
                            val now = SystemClock.elapsedRealtime()
                            var uiBytes = -1L
                            var persistBytes = -1L
                            synchronized(lock) {
                                seg.done = written
                                if (now - lastUiAt.get() >= 300L) {
                                    lastUiAt.set(now)
                                    uiBytes = plan.segments.sumOf { it.done }
                                }
                                if (now - lastPersistAt.get() >= 2000L) {
                                    lastPersistAt.set(now)
                                    persistBytes =
                                        plan.segments.sumOf { it.done }
                                }
                            }
                            if (uiBytes >= 0L) {
                                update(id) {
                                    it.copy(
                                        bytes = uiBytes,
                                        totalBytes = plan.total,
                                        status = DownloadStatus.Downloading,
                                    )
                                }
                            }
                            if (persistBytes >= 0L) {
                                update(id) {
                                    it.copy(bytes = persistBytes, totalBytes = plan.total)
                                }
                                persist()
                                saveSegments(metaFile, plan.total, plan.segments, lock)
                            }
                        }
                    }
                }
                if (currentCoroutineContext().isActive && written < seg.length) {
                    throw IOException("Bağlantı kesildi")
                }
                if (currentCoroutineContext().isActive) {
                    synchronized(lock) { seg.done = seg.length }
                }
            }
        } finally {
            unregisterCall(id, call)
        }
    }

    private suspend fun runSegmented(
        id: String,
        item: DownloadItem,
        part: File,
        metaFile: File,
        plan: SegmentMeta,
        lock: Any,
    ) {
        val wanted =
            SettingsStore.getInt("download_connections", 4).coerceIn(1, MAX_CONNECTIONS)
        val pendingCount =
            synchronized(lock) {
                plan.segments.count { it.done < it.length }
            }
        if (pendingCount == 0) return
        val workers = minOf(wanted, pendingCount).coerceAtLeast(1)
        val nextIndex = AtomicInteger(0)
        val lastUiAt = AtomicLong(0L)
        val lastPersistAt = AtomicLong(0L)
        coroutineScope {
            repeat(workers) {
                launch(Dispatchers.IO) {
                    try {
                        while (isActive) {
                            val idx = nextIndex.getAndIncrement()
                            if (idx >= plan.segments.size) break
                            val seg = plan.segments[idx]
                            val done = synchronized(lock) { seg.done }
                            if (done >= seg.length) continue
                            downloadSegment(
                                id = id,
                                item = item,
                                part = part,
                                metaFile = metaFile,
                                plan = plan,
                                seg = seg,
                                lock = lock,
                                lastUiAt = lastUiAt,
                                lastPersistAt = lastPersistAt,
                            )
                        }
                    } catch (t: Throwable) {
                        if (isActive) cancelCalls(id)
                        throw t
                    }
                }
            }
        }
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
        cancelRequested.remove(id)
        val job =
            scope.launch(start = CoroutineStart.LAZY) {
                var segmentsRef: SegmentMeta? = null
                var segmentsLock: Any? = null
                var segmentsMetaFile: File? = null
                try {
                    val finalFile = fileFor(ctx, item)
                    finalFile.parentFile?.mkdirs()
                    val part = File(finalFile.parentFile, finalFile.name + ".part")
                    val metaFile = File(finalFile.parentFile, finalFile.name + ".part.json")
                    val connections =
                        SettingsStore.getInt("download_connections", 4)
                            .coerceIn(1, MAX_CONNECTIONS)

                    var plan: SegmentMeta? = loadSegments(metaFile)
                    if (plan != null) {
                        val maxWritten =
                            plan.segments.maxOfOrNull { it.start + it.done } ?: 0L
                        if (
                            !part.exists() ||
                                part.length() < plan.total ||
                                maxWritten > plan.total
                        ) {
                            runCatching { metaFile.delete() }
                            runCatching { part.delete() }
                            plan = null
                        }
                    }
                    if (plan == null && connections > 1) {
                        val probe = probeDownload(id, item)
                        if (probe.rangeSupported && probe.total > 0L) {
                            val segments = splitSegments(probe.total, connections)
                            if (segments.size > 1) {
                                val existingPart = if (part.exists()) part.length() else 0L
                                if (existingPart >= probe.total) {
                                    runCatching { part.delete() }
                                } else {
                                    applyExistingPrefix(segments, existingPart)
                                }
                                RandomAccessFile(part, "rw").use { it.setLength(probe.total) }
                                val lock = Any()
                                saveSegments(metaFile, probe.total, segments, lock)
                                plan = SegmentMeta(probe.total, segments)
                            }
                        }
                    }

                    if (plan != null) {
                        val total = plan.total
                        val lock = Any()
                        segmentsRef = plan
                        segmentsLock = lock
                        segmentsMetaFile = metaFile
                        if (!part.exists() || part.length() < total) {
                            throw IOException("İndirme dosyası bulunamadı")
                        }
                        if (part.length() > total) {
                            RandomAccessFile(part, "rw").use { it.setLength(total) }
                        }
                        val initialDone = segmentDone(plan.segments, lock)
                        update(id) {
                            it.copy(
                                bytes = initialDone,
                                totalBytes = total,
                                status = DownloadStatus.Downloading,
                                error = null,
                            )
                        }
                        persist()
                        runSegmented(id, item, part, metaFile, plan, lock)
                        val finalDone = segmentDone(plan.segments, lock)
                        if (finalDone != total) throw IOException("İndirme tamamlanamadı")
                        if (finalFile.exists()) finalFile.delete()
                        if (!part.renameTo(finalFile)) {
                            part.copyTo(finalFile, overwrite = true)
                            part.delete()
                        }
                        runCatching { metaFile.delete() }
                        segmentsRef = null
                        update(id) {
                            it.copy(
                                bytes = total,
                                totalBytes = total,
                                status = DownloadStatus.Completed,
                                error = null,
                            )
                        }
                        persist()
                        return@launch
                    }

                    runCatching { metaFile.delete() }
                    var existing = if (part.exists()) part.length() else 0L
                    val builder = requestBuilder(item)
                    if (existing > 0L) {
                        builder.header("Range", "bytes=$existing-")
                    }
                    val httpCall = http.newCall(builder.build())
                    registerCall(id, httpCall)
                    try {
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
                            if (!isActive || id in cancelRequested || httpCall.isCanceled()) {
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
                    } finally {
                        unregisterCall(id, httpCall)
                    }
                } catch (t: Throwable) {
                    val plan = segmentsRef
                    val lock = segmentsLock
                    val meta = segmentsMetaFile
                    var segmentBytes: Long? = null
                    if (plan != null && lock != null && meta != null) {
                        saveSegments(meta, plan.total, plan.segments, lock)
                        segmentBytes = segmentDone(plan.segments, lock)
                    }
                    val cancelled =
                        t is CancellationException || id in cancelRequested
                    val wifiWait =
                        !cancelled &&
                            SettingsStore.getBool("wifi_only_downloads", false) &&
                            !isWifiConnected(ctx)
                    update(id) {
                        it.copy(
                            bytes = segmentBytes ?: it.bytes,
                            totalBytes = plan?.total ?: it.totalBytes,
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
