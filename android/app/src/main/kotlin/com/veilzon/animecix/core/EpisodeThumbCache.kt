package com.veilzon.animecix.core

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import io.github.yuroyami.libmpvkt.Mpv
import io.github.yuroyami.libmpvkt.MpvCommands
import io.github.yuroyami.libmpvkt.ScreenshotMode
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import okhttp3.OkHttpClient
import okhttp3.Request

/**
 * Bölüm kapaklarını cihazda tutar. Kapak adresi olmayan bölümler için
 * TauVideo kare önizlemesini indirir; oynatılan bölümün karesi de yedek
 * olarak aynı dosyaya yazılabilir.
 */
object EpisodeThumbCache {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val semaphore = Semaphore(4)
    private val pending = ConcurrentHashMap.newKeySet<String>()
    private val failed = ConcurrentHashMap<String, Long>()
    private const val UA =
        "Mozilla/5.0 (Linux; Android 14; SM-S921B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
    private val http =
        OkHttpClient.Builder()
            .followRedirects(true)
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .build()

    var revision by mutableIntStateOf(0)
        private set

    private fun bump() {
        if (Looper.myLooper() == Looper.getMainLooper()) revision++
        else mainHandler.post { revision++ }
    }

    private fun thumbDir(context: Context): File =
        File(context.applicationContext.filesDir, "episode_thumbs").apply { mkdirs() }

    fun cachedFile(context: Context, titleId: Long, season: Int, episode: Int): File? {
        val file = targetFile(context, titleId, season, episode)
        return file.takeIf { it.exists() && it.length() > 0L }
    }

    fun targetFile(context: Context, titleId: Long, season: Int, episode: Int): File =
        File(thumbDir(context), "${titleId}_${season}_${episode}.jpg")

    /** Kapak dosyası yoksa arka planda indirir; tamamlanınca [revision] artar. */
    fun ensure(context: Context, title: Title, season: Int, episode: Int) {
        val app = context.applicationContext
        val file = targetFile(app, title.id, season, episode)
        if (file.exists() && file.length() > 0L) return
        val key = "${title.id}_${season}_${episode}"
        val failedAt = failed[key]
        if (failedAt != null && SystemClock.elapsedRealtime() - failedAt < 60_000L) return
        if (!pending.add(key)) return
        scope.launch {
            var ok = false
            try {
                semaphore.withPermit {
                    if (file.exists() && file.length() > 0L) {
                        ok = true
                        return@withPermit
                    }
                    val url =
                        CatalogRepository.episodeThumbnail(title, season, episode).getOrNull()
                    if (!url.isNullOrBlank()) {
                        ok = downloadCover(url, file)
                    }
                }
            } catch (_: Throwable) {
                ok = false
            } finally {
                if (ok) {
                    failed.remove(key)
                    bump()
                } else {
                    failed[key] = SystemClock.elapsedRealtime()
                }
                pending.remove(key)
            }
        }
    }

    private fun looksLikeImage(bytes: ByteArray): Boolean {
        if (bytes.size < 4) return false
        val jpeg = bytes[0] == 0xFF.toByte() && bytes[1] == 0xD8.toByte()
        val png = bytes[0] == 0x89.toByte() && bytes[1] == 0x50.toByte()
        val webp =
            bytes[0] == 0x52.toByte() &&
                bytes[1] == 0x49.toByte() &&
                bytes[2] == 0x46.toByte() &&
                bytes[3] == 0x46.toByte()
        return jpeg || png || webp
    }

    private fun downloadCover(url: String, file: File): Boolean {
        val tmp = File(file.parentFile, file.nameWithoutExtension + "_net.jpg")
        val ok =
            runCatching {
                    tmp.delete()
                    val request =
                        Request.Builder()
                            .url(url)
                            .header("User-Agent", UA)
                            .header("Referer", "https://tau-video.xyz/")
                            .build()
                    val bytes =
                        http.newCall(request).execute().use { resp ->
                            if (!resp.isSuccessful) return@use null
                            resp.body?.bytes()
                        } ?: return@runCatching false
                    if (bytes.size < 500 || !looksLikeImage(bytes)) return@runCatching false
                    tmp.outputStream().use { it.write(bytes) }
                    if (file.exists()) file.delete()
                    if (tmp.renameTo(file)) {
                        true
                    } else {
                        tmp.copyTo(file, overwrite = true)
                        tmp.delete()
                        true
                    }
                }
                .getOrDefault(false)
        if (!ok) runCatching { tmp.delete() }
        return ok
    }

    /** O an oynatılan kareden kapak alır; kaynak zaten oynatıldığı için ek veri yok. */
    suspend fun captureFromPlayer(
        mpv: Mpv,
        context: Context,
        titleId: Long,
        season: Int,
        episode: Int,
    ): Boolean {
        val file = targetFile(context, titleId, season, episode)
        if (file.exists() && file.length() > 0L) return true
        val tmp = File(file.parentFile, file.nameWithoutExtension + "_cap.jpg")
        runCatching { if (tmp.exists()) tmp.delete() }
        runCatching {
            mpv.command(
                MpvCommands.screenshotToFile(tmp.absolutePath, ScreenshotMode.Video)
            )
        }
        var ok = false
        var attempts = 0
        while (attempts < 20) {
            if (tmp.exists() && tmp.length() > 500L) {
                ok =
                    tmp.renameTo(file) ||
                        runCatching {
                                tmp.copyTo(file, overwrite = true)
                                tmp.delete()
                                true
                            }
                            .getOrDefault(false)
                break
            }
            attempts++
            delay(100)
        }
        if (!ok) runCatching { tmp.delete() }
        if (ok) bump()
        return ok
    }
}
