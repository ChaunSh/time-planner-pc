package com.courseplanner.desktop

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Event-driven local reminder scheduler backed by Android system notification
 * channels and AlarmManager (zero polling loops).
 */
object ReminderScheduler {
    const val CHANNEL_EVENTS = "hkust_event_reminders"
    const val CHANNEL_SERVICE = "hkust_reminder_service"
    const val SERVICE_NOTIFICATION_ID = 41001
    private const val ALARM_REQUEST_CODE = 41002
    private const val PREFS_FIRED = "hkust_fired_reminders"
    private const val GRACE_WINDOW_MS = 90_000L

    data class PendingTrigger(
        val key: String,
        val title: String,
        val location: String,
        val startMillis: Long,
        val leadMinutes: Int,
        val triggerAtMillis: Long,
    )

    data class ScheduleData(
        val enabled: Boolean,
        val leadMinutes: List<Int>,
        val keepAliveService: Boolean,
        val language: String,
        val triggers: List<PendingTrigger>,
    )

    fun scheduleFiles(context: Context): List<File> = listOf(
        File(context.dataDir, "reminders.json"),
        File(context.filesDir, "reminders.json"),
        File(context.filesDir, "app_data/reminders.json"),
    )

    fun ensureChannels(context: Context, language: String = "zh") {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val isZh = language != "en"

        val eventChannel = NotificationChannel(
            CHANNEL_EVENTS,
            if (isZh) "日程开始提醒" else "Event reminders",
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = if (isZh) "课程、日程与截止时间开始前提醒" else "Alerts before classes, events, and deadlines start"
            enableVibration(true)
        }

        val serviceChannel = NotificationChannel(
            CHANNEL_SERVICE,
            if (isZh) "日程推送常驻服务" else "Reminder background service",
            NotificationManager.IMPORTANCE_MIN,
        ).apply {
            description = if (isZh) "极轻量本地日程提醒守护通道" else "Lightweight local reminder service status"
            setShowBadge(false)
            enableVibration(false)
            setSound(null, null)
        }

        manager.createNotificationChannel(eventChannel)
        manager.createNotificationChannel(serviceChannel)
    }

    @JvmStatic
    fun hasPermission(context: Context): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        } else {
            NotificationManagerCompat.from(context).areNotificationsEnabled()
        }
    }

    fun loadSchedule(context: Context): ScheduleData? {
        val file = scheduleFiles(context).filter { it.isFile }.maxByOrNull { it.lastModified() }
            ?: return null
        return try {
            val root = JSONObject(file.readText())
            val enabled = root.optBoolean("enabled", true)
            val keepAlive = root.optBoolean("keepAliveService", true)
            val language = root.optString("language", "zh")
            val leadsJson = root.optJSONArray("leadMinutes")
            val leads = mutableListOf<Int>()
            if (leadsJson != null) {
                for (i in 0 until leadsJson.length()) {
                    val m = leadsJson.optInt(i, -1)
                    if (m in 0..1440 && !leads.contains(m)) leads.add(m)
                }
            }
            leads.sort()
            val triggers = mutableListOf<PendingTrigger>()
            val eventsJson = root.optJSONArray("events")
            if (eventsJson != null) {
                for (i in 0 until eventsJson.length()) {
                    val ev = eventsJson.optJSONObject(i) ?: continue
                    val id = ev.optString("id", "")
                    val title = ev.optString("title", "").trim()
                    val startMillis = ev.optLong("startMillis", -1L)
                    val location = ev.optString("location", "").trim()
                    if (id.isEmpty() || title.isEmpty() || startMillis <= 0L) continue
                    for (lead in leads) {
                        val triggerAt = startMillis - lead * 60_000L
                        triggers.add(
                            PendingTrigger(
                                key = "$id:$startMillis:$lead",
                                title = title,
                                location = location,
                                startMillis = startMillis,
                                leadMinutes = lead,
                                triggerAtMillis = triggerAt,
                            ),
                        )
                    }
                }
            }
            triggers.sortBy { it.triggerAtMillis }
            ScheduleData(enabled, leads, keepAlive, language, triggers)
        } catch (_: Exception) {
            null
        }
    }

    @JvmStatic
    fun syncAndSchedule(context: Context) {
        val appCtx = context.applicationContext
        val data = loadSchedule(appCtx)
        ensureChannels(appCtx, data?.language ?: "zh")

        if (data == null || !data.enabled || data.leadMinutes.isEmpty()) {
            cancelAlarm(appCtx)
            stopPushService(appCtx)
            return
        }

        fireDueReminders(appCtx, data)
        val next = scheduleNextAlarm(appCtx, data)

        if (data.keepAliveService) {
            startOrUpdatePushService(appCtx, data.language, next)
        } else {
            stopPushService(appCtx)
        }
    }

    fun handleAlarmWakeup(context: Context) {
        val appCtx = context.applicationContext
        val data = loadSchedule(appCtx) ?: run {
            cancelAlarm(appCtx)
            stopPushService(appCtx)
            return
        }
        ensureChannels(appCtx, data.language)
        if (!data.enabled || data.leadMinutes.isEmpty()) {
            cancelAlarm(appCtx)
            stopPushService(appCtx)
            return
        }
        fireDueReminders(appCtx, data)
        val next = scheduleNextAlarm(appCtx, data)
        if (data.keepAliveService) {
            startOrUpdatePushService(appCtx, data.language, next)
        }
    }

    fun buildServiceNotification(
        context: Context,
        language: String,
        next: PendingTrigger?,
    ): Notification {
        ensureChannels(context, language)
        val isZh = language != "en"
        val launchIntent = Intent(context, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val contentPending = PendingIntent.getActivity(
            context,
            SERVICE_NOTIFICATION_ID,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val contentText = if (next != null) {
            val timeStr = SimpleDateFormat("HH:mm", Locale.getDefault()).format(Date(next.triggerAtMillis))
            if (isZh) "下一次提醒：${next.title} · $timeStr" else "Next alert: ${next.title} · $timeStr"
        } else {
            if (isZh) "日程提醒守护运行中" else "Schedule reminder service active"
        }

        return NotificationCompat.Builder(context, CHANNEL_SERVICE)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(R.string.app_name))
            .setContentText(contentText)
            .setOngoing(true)
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setContentIntent(contentPending)
            .build()
    }

    @JvmStatic
    fun sendTestNotification(context: Context, title: String, body: String): Boolean {
        if (!hasPermission(context)) return false
        ensureChannels(context)
        postEventNotification(context, title, body, System.currentTimeMillis(), 41999)
        return true
    }

    private fun fireDueReminders(context: Context, data: ScheduleData) {
        if (!hasPermission(context)) return
        val now = System.currentTimeMillis()
        val prefs = context.getSharedPreferences(PREFS_FIRED, Context.MODE_PRIVATE)
        pruneFired(prefs, now)

        val isZh = data.language != "en"
        val timeFmt = SimpleDateFormat("HH:mm", Locale.getDefault())

        for (trigger in data.triggers) {
            if (trigger.triggerAtMillis > now + 5_000L) break
            if (trigger.triggerAtMillis < now - GRACE_WINDOW_MS) continue
            if (prefs.contains(trigger.key)) continue

            val startStr = timeFmt.format(Date(trigger.startMillis))
            val leadText = when {
                trigger.leadMinutes <= 0 -> if (isZh) "现在开始" else "Starting now"
                isZh -> "将在 ${trigger.leadMinutes} 分钟后开始"
                else -> "Starts in ${trigger.leadMinutes} min"
            }
            val body = buildString {
                append(leadText)
                append(" · ")
                append(startStr)
                if (trigger.location.isNotBlank()) {
                    append(" · ")
                    append(trigger.location)
                }
            }
            val notifId = (trigger.key.hashCode() and 0x7FFFFFFF).coerceAtLeast(42000)
            postEventNotification(context, trigger.title, body, trigger.startMillis, notifId)
            prefs.edit().putLong(trigger.key, now).apply()
        }
    }

    private fun pruneFired(prefs: android.content.SharedPreferences, now: Long) {
        val cutoff = now - 48 * 3_600_000L
        val editor = prefs.edit()
        var changed = false
        for ((k, v) in prefs.all) {
            if (v is Long && v < cutoff) {
                editor.remove(k)
                changed = true
            }
        }
        if (changed) editor.apply()
    }

    private fun postEventNotification(
        context: Context,
        title: String,
        body: String,
        startMillis: Long,
        notificationId: Int,
    ) {
        val intent = Intent(context, MainActivity::class.java).apply {
            action = "com.courseplanner.desktop.WIDGET_OPEN"
            putExtra("dateMillis", startMillis)
            addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        val pending = PendingIntent.getActivity(
            context,
            notificationId,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(context, CHANNEL_EVENTS)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_EVENT)
            .setAutoCancel(true)
            .setDefaults(NotificationCompat.DEFAULT_ALL)
            .setContentIntent(pending)
            .build()

        try {
            NotificationManagerCompat.from(context).notify(notificationId, notification)
        } catch (_: SecurityException) {
            // Permission may have been revoked between check and notify.
        }
    }

    fun scheduleNextAlarm(context: Context, data: ScheduleData): PendingTrigger? {
        val now = System.currentTimeMillis()
        val prefs = context.getSharedPreferences(PREFS_FIRED, Context.MODE_PRIVATE)
        val next = data.triggers.firstOrNull {
            it.triggerAtMillis > now + 5_000L && !prefs.contains(it.key)
        }
        val manager = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        val pending = alarmPendingIntent(context)
        if (next == null) {
            manager.cancel(pending)
            return null
        }

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                if (manager.canScheduleExactAlarms()) {
                    manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.triggerAtMillis, pending)
                } else {
                    manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.triggerAtMillis, pending)
                }
            } else {
                manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.triggerAtMillis, pending)
            }
        } catch (_: SecurityException) {
            manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.triggerAtMillis, pending)
        }
        return next
    }

    private fun alarmPendingIntent(context: Context): PendingIntent {
        val intent = Intent(context, ReminderAlarmReceiver::class.java).apply {
            action = "com.courseplanner.desktop.ACTION_EVENT_REMINDER"
        }
        return PendingIntent.getBroadcast(
            context,
            ALARM_REQUEST_CODE,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun cancelAlarm(context: Context) {
        val manager = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        manager.cancel(alarmPendingIntent(context))
    }

    private fun startOrUpdatePushService(
        context: Context,
        language: String,
        next: PendingTrigger?,
    ) {
        val intent = Intent(context, ReminderPushService::class.java).apply {
            putExtra("language", language)
            if (next != null) {
                putExtra("nextTitle", next.title)
                putExtra("nextTriggerAt", next.triggerAtMillis)
            }
        }
        try {
            ContextCompat.startForegroundService(context, intent)
        } catch (_: Exception) {
            // Android 12+ may restrict background FGS launch if invoked outside foreground;
            // AlarmManager still delivers scheduled reminders independently.
        }
    }

    private fun stopPushService(context: Context) {
        try {
            context.stopService(Intent(context, ReminderPushService::class.java))
        } catch (_: Exception) {
            // Ignore when service is not running.
        }
    }
}
