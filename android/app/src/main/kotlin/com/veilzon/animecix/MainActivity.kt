package com.veilzon.animecix

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import com.veilzon.animecix.core.DownloadManager
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.SettingsStore
import com.veilzon.animecix.core.SyncStore
import com.veilzon.animecix.core.WatchStore

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        SettingsStore.init(applicationContext)
        WatchStore.init(applicationContext)
        LibraryStore.init(applicationContext)
        DownloadManager.init(applicationContext)
        SyncStore.init(applicationContext)
        if (SyncStore.isPaired()) SyncService.start(applicationContext)
        enableEdgeToEdge()
        setContent {
            val settingsRevision = SettingsStore.appearanceRevision
            val themeMode =
                remember(settingsRevision) {
                    when (SettingsStore.getString("app_theme", "dark").lowercase()) {
                        "light" -> AppThemeMode.Light
                        "amoled" -> AppThemeMode.Amoled
                        else -> AppThemeMode.Dark
                    }
                }
            val palette =
                remember(settingsRevision) {
                    SettingsStore.getString("theme_palette", "koyu")
                }
            val textScale =
                remember(settingsRevision) {
                    when (SettingsStore.getString("text_scale", "normal").lowercase()) {
                        "small" -> 0.9f
                        "large" -> 1.12f
                        else -> 1f
                    }
                }
            val baseDensity = LocalDensity.current
            CompositionLocalProvider(
                LocalDensity provides
                    Density(
                        density = baseDensity.density,
                        fontScale = baseDensity.fontScale * textScale,
                    )
            ) {
                AnimecixTheme(themeMode, palette) {
                    AnimecixApp(
                        themeMode = themeMode,
                        onThemeChange = { mode ->
                            SettingsStore.update("app_theme", mode.name.lowercase())
                        },
                    )
                }
            }
        }
    }
}
