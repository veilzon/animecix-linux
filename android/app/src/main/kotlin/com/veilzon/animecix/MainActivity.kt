package com.veilzon.animecix

import android.content.Context
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val context = LocalContext.current
            val prefs = remember { context.getSharedPreferences("animecix_ui", Context.MODE_PRIVATE) }
            var themeMode by remember {
                val saved = prefs.getString("theme", AppThemeMode.Dark.name)
                mutableStateOf(
                    runCatching { AppThemeMode.valueOf(saved ?: AppThemeMode.Dark.name) }
                        .getOrDefault(AppThemeMode.Dark)
                )
            }
            AnimecixTheme(themeMode) {
                AnimecixApp(
                    themeMode = themeMode,
                    onThemeChange = { mode ->
                        themeMode = mode
                        prefs.edit().putString("theme", mode.name).apply()
                    },
                )
            }
        }
    }
}
