package com.courseplanner.desktop

import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.ServiceCompat

/**
 * Ultra-lightweight persistent local reminder service.
 * Holds no WebView, no threads, and no polling timers — it only keeps a
 * minimized silent foreground notification so Android preserves scheduled
 * event alerts reliably in the background.
 */
class ReminderPushService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val data = ReminderScheduler.loadSchedule(applicationContext)
        if (data == null || !data.enabled || !data.keepAliveService || data.leadMinutes.isEmpty()) {
            stopSelf()
            return START_NOT_STICKY
        }

        val next = ReminderScheduler.scheduleNextAlarm(applicationContext, data)
        val notification = ReminderScheduler.buildServiceNotification(
            applicationContext,
            data.language,
            next,
        )

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceCompat.startForeground(
                this,
                ReminderScheduler.SERVICE_NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
            )
        } else {
            startForeground(ReminderScheduler.SERVICE_NOTIFICATION_ID, notification)
        }

        return START_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        val data = ReminderScheduler.loadSchedule(applicationContext)
        if (data != null && data.enabled && data.leadMinutes.isNotEmpty()) {
            ReminderScheduler.scheduleNextAlarm(applicationContext, data)
        }
        super.onTaskRemoved(rootIntent)
    }
}
