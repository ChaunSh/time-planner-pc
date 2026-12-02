package com.courseplanner.desktop

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.core.view.WindowInsetsControllerCompat
import java.lang.ref.WeakReference
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * Native Android bridge for validated external browser opening, system bar
 * theme harmonization, AppWidget pinning/status, QR scanning, and notifications.
 */
object AndroidSystemBridge {
    private val mainHandler = Handler(Looper.getMainLooper())
    @Volatile
    private var currentActivity: WeakReference<MainActivity>? = null

    fun attachActivity(activity: MainActivity) {
        currentActivity = WeakReference(activity)
    }

    fun detachActivity(activity: MainActivity) {
        if (currentActivity?.get() === activity) {
            currentActivity = null
        }
    }

    @JvmStatic
    fun openExternalUrl(context: Context, url: String): Boolean {
        return try {
            val uri = Uri.parse(url)
            if (uri.scheme != "https") return false
            val intent = Intent(Intent.ACTION_VIEW, uri).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            true
        } catch (_: Exception) {
            false
        }
    }

    @JvmStatic
    fun setSystemBars(surfaceHex: String, isDark: Boolean) {
        val color = try {
            Color.parseColor(surfaceHex)
        } catch (_: Exception) {
            return
        }
        mainHandler.post {
            val activity = currentActivity?.get() ?: return@post
            val window = activity.window ?: return@post
            window.decorView.setBackgroundColor(color)
            activity.findViewById<android.view.View>(android.R.id.content)?.setBackgroundColor(color)
            val controller = WindowInsetsControllerCompat(window, window.decorView)
            controller.isAppearanceLightStatusBars = !isDark
            controller.isAppearanceLightNavigationBars = !isDark
        }
    }

    @JvmStatic
    fun widgetCount(context: Context): Int {
        return try {
            val manager = AppWidgetManager.getInstance(context)
            manager.getAppWidgetIds(
                ComponentName(context, CoursePlannerWidgetProvider::class.java),
            ).size
        } catch (_: Exception) {
            0
        }
    }

    @JvmStatic
    fun canPinWidget(context: Context): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            try {
                AppWidgetManager.getInstance(context).isRequestPinAppWidgetSupported
            } catch (_: Exception) {
                false
            }
        } else {
            false
        }
    }

    @JvmStatic
    fun requestPinWidget(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return false
        return try {
            val manager = AppWidgetManager.getInstance(context)
            if (!manager.isRequestPinAppWidgetSupported) return false
            manager.requestPinAppWidget(
                ComponentName(context, CoursePlannerWidgetProvider::class.java),
                null,
                null,
            )
        } catch (_: Exception) {
            false
        }
    }

    @JvmStatic
    fun refreshWidgets(context: Context) {
        try {
            CoursePlannerWidgetProvider.clearDirty(context)
            CoursePlannerWidgetProvider.refreshAll(context)
        } catch (_: Exception) {
            // Best-effort refresh.
        }
    }

    /** Blocking bridge called on a Rust background thread to run native camera QR scanning. */
    @JvmStatic
    fun scanQrCode(): String? {
        val activity = currentActivity?.get() ?: return null
        val latch = CountDownLatch(1)
        val resultRef = AtomicReference<String?>(null)
        mainHandler.post {
            try {
                activity.launchQrScan { decoded ->
                    resultRef.set(decoded)
                    latch.countDown()
                }
            } catch (_: Exception) {
                latch.countDown()
            }
        }
        latch.await(180, TimeUnit.SECONDS)
        return resultRef.get()
    }

    @JvmStatic
    fun hasNotificationPermission(context: Context): Boolean =
        ReminderScheduler.hasPermission(context)

    @JvmStatic
    fun requestNotificationPermission(): Boolean {
        val activity = currentActivity?.get() ?: return false
        val latch = CountDownLatch(1)
        val grantedRef = AtomicBoolean(false)
        mainHandler.post {
            try {
                activity.requestPostNotifications { granted ->
                    grantedRef.set(granted)
                    latch.countDown()
                }
            } catch (_: Exception) {
                latch.countDown()
            }
        }
        latch.await(60, TimeUnit.SECONDS)
        return grantedRef.get()
    }

    @JvmStatic
    fun syncReminders(context: Context) {
        try {
            ReminderScheduler.syncAndSchedule(context)
        } catch (_: Exception) {
            // Best-effort schedule sync.
        }
    }

    @JvmStatic
    fun sendTestNotification(context: Context, title: String, body: String): Boolean {
        return try {
            ReminderScheduler.sendTestNotification(context, title, body)
        } catch (_: Exception) {
            false
        }
    }
}
