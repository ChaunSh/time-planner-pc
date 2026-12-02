package com.courseplanner.desktop

import android.content.Context
import android.content.Intent
import java.io.File

/** Latest explicit widget destination, consumed once when the webview is ready. */
object WidgetNavigation {
    private var pendingDate: String? = null
    private var pendingPage: String? = null

    @Synchronized
    fun capture(intent: Intent?) {
        val action = intent?.action ?: return
        if (action == "com.courseplanner.desktop.WIDGET_OPEN") {
            val millis = intent.getLongExtra("dateMillis", Long.MIN_VALUE)
            intent.action = null
            intent.removeExtra("dateMillis")
            if (millis in 0L..4_102_444_800_000L) {
                pendingDate = millis.toString()
            }
            return
        }
        if (action == "com.courseplanner.desktop.WIDGET_OPEN_PAGE") {
            val page = intent.getStringExtra("page")
            intent.action = null
            intent.removeExtra("page")
            if (page in setOf("calendar", "courses", "semesters", "canvas", "settings")) {
                pendingPage = page
            }
        }
    }

    @JvmStatic
    @Synchronized
    fun take(): String? = pendingDate.also { pendingDate = null }

    @JvmStatic
    @Synchronized
    fun takePage(): String? = pendingPage.also { pendingPage = null }

    @JvmStatic
    fun markScheduleDirty(context: Context) {
        // No schedule data is written here; the marker only invalidates the forecast.
        File(context.dataDir, "widget-dirty").writeText("1")
        CoursePlannerWidgetProvider.refreshAll(context)
    }
}
