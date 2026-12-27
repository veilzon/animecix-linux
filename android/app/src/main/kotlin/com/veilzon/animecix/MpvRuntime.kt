package com.veilzon.animecix

import android.content.Context
import com.veilzon.animecix.core.SettingsStore
import io.github.yuroyami.libmpvkt.HwdecMode
import io.github.yuroyami.libmpvkt.KeepOpenMode
import io.github.yuroyami.libmpvkt.VideoOutput
import io.github.yuroyami.libmpvkt.view.MpvOptions
import java.io.File

/**
 * Android'de libmpv için gerekli dosyaları hazırlar:
 * - https için CA sertifika paketi (Mbed TLS sistem deposunu okuyamaz)
 * - libass için TrueType altyazı fontu (`<config-dir>/subfont.ttf`)
 * - gölgelendirici önbellek klasörü
 */
object MpvRuntime {
    private const val USER_AGENT =
        "Mozilla/5.0 (Linux; Android 14; SM-S921B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

    @Volatile
    private var cachedKey: String? = null
    @Volatile
    private var cached: MpvOptions? = null

    fun options(context: Context): MpvOptions {
        // Yalnızca mpv'yi ilgilendiren ayarlar değişince yeni seçenek üret;
        // diğer ayar değişiklikleri açık oynatma oturumunu etkilemez.
        val hwdecSetting = SettingsStore.getString("hwdec", "off")
        val forwardMb = SettingsStore.getInt("mpv_cache_forward_mb", 64)
        val backMb = SettingsStore.getInt("mpv_cache_back_mb", 16)
        val key = "$hwdecSetting|$forwardMb|$backMb"
        cached?.takeIf { cachedKey == key }?.let { return it }
        return synchronized(this) {
            cached?.takeIf { cachedKey == key }
                ?: buildOptions(context.applicationContext).also {
                    cached = it
                    cachedKey = key
                }
        }
    }

    private fun buildOptions(app: Context): MpvOptions {
        val files = app.filesDir
        files.mkdirs()

        val caFile = File(files, "cacert.pem")
        if (!caFile.exists() || caFile.length() < 1_000L) {
            runCatching {
                app.assets.open("cacert.pem").use { input ->
                    caFile.outputStream().use { output -> input.copyTo(output) }
                }
            }
        }

        val configDir = File(files, "mpv-config").apply { mkdirs() }
        val subFont = File(configDir, "subfont.ttf")
        if (!subFont.exists() || subFont.length() < 10_000L) {
            runCatching {
                app.resources.openRawResource(R.font.google_sans_flex).use { input ->
                    subFont.outputStream().use { output -> input.copyTo(output) }
                }
            }
        }

        val cacheDir = File(app.cacheDir, "mpv-cache").apply { mkdirs() }
        val hwdec =
            if (SettingsStore.getString("hwdec", "off").equals("auto", ignoreCase = true)) {
                HwdecMode.Auto
            } else {
                HwdecMode.No
            }
        val cacheForwardMb = SettingsStore.getInt("mpv_cache_forward_mb", 64).coerceIn(16, 512)
        val cacheBackMb = SettingsStore.getInt("mpv_cache_back_mb", 16).coerceIn(4, 128)

        return MpvOptions(
            configDir = configDir,
            cacheDir = cacheDir,
            vo = VideoOutput.Gpu,
            hwdec = hwdec,
            tlsCaFile = caFile.takeIf { it.exists() && it.length() > 1_000L },
            profile = "fast",
            audioLanguages = listOf("jpn", "ja", "japanese", "tur", "tr", "turkish"),
            subtitleLanguages = listOf("tur", "tr", "turkish", "eng", "en", "english"),
            keepOpen = KeepOpenMode.Yes,
            inputDefaultBindings = false,
            extra =
                mapOf(
                    "user-agent" to USER_AGENT,
                    "osd-level" to "0",
                    "demuxer-max-bytes" to "${cacheForwardMb}MiB",
                    "demuxer-max-back-bytes" to "${cacheBackMb}MiB",
                ),
        )
    }
}
