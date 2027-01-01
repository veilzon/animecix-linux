package com.veilzon.animecix

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import com.veilzon.animecix.core.SyncEngine
import com.veilzon.animecix.core.SyncStore
import kotlin.concurrent.thread

/**
 * Yeniden başlatmadan sonra eşitleme servisini hemen değil, cihaz açıldıktan
 * 2 dakika sonra başlatır; Android'in arka plan başlatma kısıtına takılırsa
 * çökmeden tek seferlik sessiz eşitleme yapar.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        when (intent?.action) {
            Intent.ACTION_BOOT_COMPLETED -> {
                SyncStore.init(context)
                if (SyncStore.isPaired()) scheduleDelayedSync(context)
            }
            ACTION_DELAYED_SYNC -> {
                val pending = goAsync()
                val app = context.applicationContext
                thread(name = "animecix-boot-sync") {
                    runCatching {
                        SyncStore.init(app)
                        if (SyncStore.isPaired()) {
                            SyncEngine.syncOnce(app)
                            SyncService.start(app)
                        }
                    }
                    pending.finish()
                }
            }
        }
    }

    private fun scheduleDelayedSync(context: Context) {
        val app = context.applicationContext
        val alarm = app.getSystemService(Context.ALARM_SERVICE) as? AlarmManager ?: return
        val intent = Intent(app, BootReceiver::class.java).setAction(ACTION_DELAYED_SYNC)
        val pending =
            PendingIntent.getBroadcast(
                app,
                47821,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        runCatching {
            alarm.set(
                AlarmManager.ELAPSED_REALTIME_WAKEUP,
                SystemClock.elapsedRealtime() + DELAY_MS,
                pending,
            )
        }
    }

    companion object {
        private const val ACTION_DELAYED_SYNC = "com.veilzon.animecix.action.DELAYED_SYNC"
        private const val DELAY_MS = 2 * 60 * 1000L
    }
}
