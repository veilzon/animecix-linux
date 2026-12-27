package com.veilzon.animecix.core

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import io.github.yuroyami.libmpvkt.Mpv
import io.github.yuroyami.libmpvkt.MpvCommands
import io.github.yuroyami.libmpvkt.ScreenshotMode
import java.io.File
import kotlinx.coroutines.delay

/**
 * Bölüm kapağı olmayan bölümler için oynatılan video kaynağından kare alır.
 * Ek internet tüketmez; kare doğrudan oynatıcının çözebildiği akıştan alınır.
 */
object EpisodeThumbCache {
    private val mainHandler = Handler(Looper.getMainLooper())

    var revision by mutableIntStateOf(0)
        private set

    private fun bump() {
        if (Looper.myLooper() == Looper.getMainLooper()) revision++
        else mainHandler.post { revision++ }
    }

    private fun thumbDir(context: Context): File =
        File(context.applicationContext.cacheDir, "episode_thumbs").apply { mkdirs() }

    fun cachedFile(context: Context, titleId: Long, season: Int, episode: Int): File? {
        val file = targetFile(context, titleId, season, episode)
        return file.takeIf { it.exists() && it.length() > 0L }
    }

    fun targetFile(context: Context, titleId: Long, season: Int, episode: Int): File =
        File(thumbDir(context), "${titleId}_${season}_${episode}.jpg")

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
