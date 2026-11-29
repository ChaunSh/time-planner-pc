package com.courseplanner.desktop

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File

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
            File(context.getExternalFilesDir(null), "widget.json"),
        )
    }

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        for (appWidgetId in appWidgetIds) {
            appWidgetManager.updateAppWidget(appWidgetId, buildViews(context))
        }
    }

    private fun buildViews(context: Context): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_course_planner)
        val launchIntent = Intent(context, MainActivity::class.java)
        val pendingIntent = PendingIntent.getActivity(
            context,
            0,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        views.setOnClickPendingIntent(R.id.widget_root, pendingIntent)

        val snapshot = readSnapshot(context)
        if (snapshot == null) {
            views.setTextViewText(R.id.widget_title, context.getString(R.string.widget_title))
            views.setTextViewText(R.id.widget_next_label, context.getString(R.string.widget_empty))
            views.setTextViewText(R.id.widget_next_title, "")
            views.setTextViewText(R.id.widget_next_meta, "")
            views.setTextViewText(R.id.widget_later, "")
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
        val laterLines = mutableListOf<String>()
        if (later != null) {
            for (index in 0 until minOf(later.length(), 2)) {
                val item = later.optJSONObject(index) ?: continue
                val allDay = item.optBoolean("allDay", false)
                val time = if (allDay) context.getString(R.string.widget_all_day) else item.optString("time", "")
                laterLines.add("$time  ${item.optString("title", "")}")
            }
        }
        views.setTextViewText(R.id.widget_later, laterLines.joinToString("\n"))
        views.setViewVisibility(
            R.id.widget_later,
            if (laterLines.isEmpty()) View.GONE else View.VISIBLE,
        )

        val deadline = snapshot.optJSONObject("deadline")
        if (deadline == null) {
            views.setViewVisibility(R.id.widget_deadline, View.GONE)
        } else {
            views.setViewVisibility(R.id.widget_deadline, View.VISIBLE)
            views.setTextViewText(
                R.id.widget_deadline,
                "${context.getString(R.string.widget_due)} ${deadline.optString("title", "")} · ${deadline.optString("time", "")}",
            )
        }
        return views
    }

    private fun readSnapshot(context: Context): JSONObject? {
        val file = snapshotFiles(context).firstOrNull { it.isFile } ?: return null
        return try {
            JSONObject(file.readText())
        } catch (_: Exception) {
            null
        }
    }
}
