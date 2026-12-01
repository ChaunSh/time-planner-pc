package com.courseplanner.desktop

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import org.json.JSONArray
import java.io.File
import java.text.SimpleDateFormat
import java.util.Locale
import java.util.TimeZone
import java.util.Calendar

class CoursePlannerWidgetProvider : AppWidgetProvider() {
    companion object {
        fun refreshAll(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(
                android.content.ComponentName(context, CoursePlannerWidgetProvider::class.java),
            )
            if (ids.isEmpty()) return
            val provider = CoursePlannerWidgetProvider()
            provider.onUpdate(context, manager, ids)
        }

        fun snapshotFiles(context: Context): List<File> = listOf(
            File(context.dataDir, "widget.json"),
            File(context.filesDir, "widget.json"),
            File(context.filesDir, "app_data/widget.json"),
        )
    }

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        for (appWidgetId in appWidgetIds) {
            appWidgetManager.updateAppWidget(appWidgetId, buildViews(context, appWidgetId))
        }
    }

    private fun buildViews(context: Context, widgetId: Int): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_course_planner)
        fun openDate(viewId: Int, slot: Int, timestamp: Long) {
            if (timestamp < 0L || timestamp > 4_102_444_800_000L) return
            val intent = Intent(context, MainActivity::class.java).apply {
                action = "com.courseplanner.desktop.WIDGET_OPEN"
                putExtra("dateMillis", timestamp)
                addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            }
            views.setOnClickPendingIntent(viewId, PendingIntent.getActivity(context,
                widgetId * 8 + slot, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
        }
        val launchIntent = Intent(context, MainActivity::class.java)
        val pendingIntent = PendingIntent.getActivity(
            context,
            0,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        views.setOnClickPendingIntent(R.id.widget_root, pendingIntent)
        val refresh = Intent(context, CoursePlannerWidgetProvider::class.java).apply {
            action = AppWidgetManager.ACTION_APPWIDGET_UPDATE
            putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, AppWidgetManager.getInstance(context)
                .getAppWidgetIds(android.content.ComponentName(context, CoursePlannerWidgetProvider::class.java)))
        }
        views.setOnClickPendingIntent(R.id.widget_refresh, PendingIntent.getBroadcast(
            context, 0, refresh, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        ))

        val snapshot = readSnapshot(context)?.let { currentSnapshot(context, it) }
        if (snapshot == null || isStale(context, snapshot)) {
            views.setTextViewText(R.id.widget_title, context.getString(R.string.widget_title))
            views.setTextViewText(R.id.widget_next_label, context.getString(if (snapshot == null) R.string.widget_empty else R.string.widget_stale))
            views.setTextViewText(R.id.widget_next_title, "")
            views.setTextViewText(R.id.widget_next_meta, "")
            views.setTextViewText(R.id.widget_later, "")
            views.setTextViewText(R.id.widget_later_second, "")
            views.setTextViewText(R.id.widget_deadline, "")
            views.setTextViewText(R.id.widget_semester, "")
            return views
        }

        views.setTextViewText(R.id.widget_title, context.getString(R.string.widget_title))
        views.setTextViewText(
            R.id.widget_semester,
            snapshot.optString("semester", ""),
        )

        val next = snapshot.optJSONObject("next")
        if (next == null) {
            views.setTextViewText(R.id.widget_next_label, context.getString(R.string.widget_next))
            views.setTextViewText(R.id.widget_next_title, context.getString(R.string.widget_no_more))
            views.setTextViewText(R.id.widget_next_meta, "")
        } else {
            openDate(R.id.widget_next_title, 1, next.optLong("startMillis", -1))
            openDate(R.id.widget_next_meta, 1, next.optLong("startMillis", -1))
            views.setTextViewText(R.id.widget_next_label, context.getString(R.string.widget_next))
            views.setTextViewText(R.id.widget_next_title, next.optString("title", ""))
            val allDay = next.optBoolean("allDay", false)
            val time = if (allDay) context.getString(R.string.widget_all_day) else next.optString("time", "")
            val location = next.optString("location", "")
            views.setTextViewText(
                R.id.widget_next_meta,
                if (location.isBlank()) time else "$time · $location",
            )
        }

        val later = snapshot.optJSONArray("later")
        val laterViews = intArrayOf(R.id.widget_later, R.id.widget_later_second)
        for (index in laterViews.indices) {
                val item = later?.optJSONObject(index)
                val viewId = laterViews[index]
                if (item == null) { views.setViewVisibility(viewId, View.GONE); continue }
                val allDay = item.optBoolean("allDay", false)
                val time = if (allDay) context.getString(R.string.widget_all_day) else item.optString("time", "")
                views.setTextViewText(viewId, "$time  ${item.optString("title", "")}")
                views.setViewVisibility(viewId, View.VISIBLE)
                openDate(viewId, 2 + index, item.optLong("startMillis", -1))
        }

        val deadline = snapshot.optJSONObject("deadline")
        if (deadline == null) {
            views.setViewVisibility(R.id.widget_deadline, View.GONE)
        } else {
            openDate(R.id.widget_deadline, 4, deadline.optLong("dueMillis", -1))
            views.setViewVisibility(R.id.widget_deadline, View.VISIBLE)
            views.setTextViewText(
                R.id.widget_deadline,
                "${context.getString(R.string.widget_due)} ${deadline.optString("title", "")} · ${deadline.optString("time", "")}",
            )
        }
        return views
    }

    // Older snapshots do not have a forecast and cannot be safely refreshed.
    private fun isStale(context: Context, snapshot: JSONObject): Boolean {
        val generatedAt = snapshot.optString("generatedAt", "")
        val timestamp = try {
            SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.US).apply {
                timeZone = TimeZone.getTimeZone("UTC")
                isLenient = false
            }.parse(generatedAt)?.time
        } catch (_: Exception) {
            null
        } ?: return true
        val dirty = File(context.dataDir, "widget-dirty")
        return isForecastStale(System.currentTimeMillis(), timestamp, snapshot.optLong("validUntil", 0L),
            if (dirty.isFile) dirty.lastModified() else null)
    }

    // The shared application projects recurrence and exceptions into a bounded
    // forecast. Refilter it on every launcher update, even after app exit.
    private fun currentSnapshot(context: Context, snapshot: JSONObject): JSONObject {
        if (isStale(context, snapshot)) return snapshot
        val now = System.currentTimeMillis()
        val tomorrow = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
            add(Calendar.DAY_OF_MONTH, 1)
        }.timeInMillis
        val items = snapshot.optJSONArray("candidates") ?: return snapshot
        val candidates = mutableListOf<JSONObject>()
        for (index in 0 until items.length()) {
            val item = items.optJSONObject(index) ?: continue
            candidates.add(item)
        }
        val current = upcomingItems(candidates, now, tomorrow,
            { it.optLong("startMillis", Long.MAX_VALUE) }, { it.optLong("endMillis", 0L) })
        snapshot.put("next", current.firstOrNull() ?: JSONObject.NULL)
        snapshot.put("later", JSONArray(current.drop(1).take(2)))
        val deadlines = snapshot.optJSONArray("deadlines")
        var nextDeadline: JSONObject? = null
        if (deadlines != null) for (index in 0 until deadlines.length()) {
            val item = deadlines.optJSONObject(index) ?: continue
            val due = item.optLong("dueMillis", 0L)
            if (due > now && (nextDeadline == null || due < nextDeadline.optLong("dueMillis"))) nextDeadline = item
        }
        snapshot.put("deadline", nextDeadline ?: JSONObject.NULL)
        return snapshot
    }

    private fun readSnapshot(context: Context): JSONObject? {
        val file = snapshotFiles(context).filter { it.isFile }.maxByOrNull { it.lastModified() } ?: return null
        return try {
            JSONObject(file.readText())
        } catch (_: Exception) {
            null
        }
    }
}
