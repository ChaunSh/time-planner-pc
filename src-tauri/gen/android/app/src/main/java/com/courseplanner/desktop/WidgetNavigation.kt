package com.courseplanner.desktop

import android.content.Intent
import android.content.Context
import java.io.File

/** Latest explicit widget destination, consumed once when the webview is ready. */
object WidgetNavigation {
    private var pending: String? = null
    @Synchronized fun capture(intent: Intent?) {
        if (intent?.action != "com.courseplanner.desktop.WIDGET_OPEN") return
        val millis = intent.getLongExtra("dateMillis", Long.MIN_VALUE)
        intent.action = null
        intent.removeExtra("dateMillis")
        if (millis < 0L || millis > 4_102_444_800_000L) return // 1970–2100
        pending = millis.toString()
    }
    @JvmStatic @Synchronized fun take(): String? = pending.also { pending = null }
    @JvmStatic fun markScheduleDirty(context: Context) {
        // No schedule data is written here; the marker only invalidates the forecast.
        File(context.dataDir, "widget-dirty").writeText("1")
        CoursePlannerWidgetProvider.refreshAll(context)
    }
}
