package com.veilzon.animecix

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.veilzon.animecix.core.SyncStore

/** Yeniden başlatmadan sonra eşleştirme varsa eşitleme servisini geri açar. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        if (intent?.action != Intent.ACTION_BOOT_COMPLETED) return
        SyncStore.init(context)
        if (SyncStore.isPaired()) SyncService.start(context)
    }
}
