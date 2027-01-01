package com.veilzon.animecix

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.SyncEngine
import com.veilzon.animecix.core.SyncStore
import com.veilzon.animecix.core.WatchStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Uygulama kapalıyken de masaüstüyle veri eşitlemeyi sürdüren ön plan servisi. */
class SyncService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var job: Job? = null
    private var foregroundOk = false
    @Volatile private var lastNotificationText = ""

    override fun onCreate() {
        super.onCreate()
        createChannel()
        foregroundOk =
            runCatching {
                    startForegroundCompat(buildNotification("Eşitleme hazır"))
                }
                .isSuccess
        if (!foregroundOk) {
            stopSelf()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!foregroundOk) {
            stopSelf()
            return START_NOT_STICKY
        }
        SyncStore.init(applicationContext)
        WatchStore.init(applicationContext)
        LibraryStore.init(applicationContext)
        if (!SyncStore.isPaired()) {
            stopSelf()
            return START_NOT_STICKY
        }
        ensureLoop()
        return START_STICKY
    }

    private fun ensureLoop() {
        if (job?.isActive == true) return
        job =
            scope.launch {
                while (isActive && SyncStore.isPaired()) {
                    val ok = SyncEngine.syncOnce(applicationContext)
                    withContext(Dispatchers.Main) {
                        val manager = getSystemService(NotificationManager::class.java)
                        val text =
                            if (ok) "Bağlı • ${SyncStore.name()}"
                            else "Bağlantı bekleniyor • ${SyncStore.name()}"
                        if (text != lastNotificationText) {
                            lastNotificationText = text
                            manager?.notify(NOTIFICATION_ID, buildNotification(text))
                        }
                    }
                    delay(1000L)
                }
                if (!SyncStore.isPaired()) stopSelf()
            }
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel =
                NotificationChannel(
                    CHANNEL_ID,
                    "Veri eşitleme",
                    NotificationManager.IMPORTANCE_LOW,
                ).apply {
                    description = "Telefon ve bilgisayar arasındaki veri eşitlemesi"
                    setShowBadge(false)
                }
            getSystemService(NotificationManager::class.java)?.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(text: String): Notification {
        val intent = Intent(this, MainActivity::class.java)
        val pending =
            PendingIntent.getActivity(
                this,
                0,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle("AnimeciX eşitleme")
            .setContentText(text)
            .setContentIntent(pending)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    }

    private fun startForegroundCompat(notification: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    override fun onDestroy() {
        job?.cancel()
        scope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        private const val CHANNEL_ID = "animecix_sync"
        private const val NOTIFICATION_ID = 4101

        fun start(context: Context) {
            SyncStore.init(context)
            if (!SyncStore.isPaired()) return
            runCatching {
                context.startForegroundService(Intent(context, SyncService::class.java))
            }
        }

        fun stop(context: Context) {
            runCatching { context.stopService(Intent(context, SyncService::class.java)) }
        }
    }
}
