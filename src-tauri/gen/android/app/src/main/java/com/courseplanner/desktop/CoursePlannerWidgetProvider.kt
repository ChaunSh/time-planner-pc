package com.courseplanner.desktop

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import java.util.TimeZone

class CoursePlannerWidgetProvider : AppWidgetProvider() {
    companion object {
        private const val DAY_MS = 86_400_000L

        fun refreshAll(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(
                ComponentName(context, CoursePlannerWidgetProvider::class.java),
            )
            if (ids.isEmpty()) return
            val provider = CoursePlannerWidgetProvider()
            provider.onUpdate(context, manager, ids)
        }

        fun clearDirty(context: Context) {
            try {
                val dirty = File(context.dataDir, "widget-dirty")
                if (dirty.isFile) dirty.delete()
            } catch (_: Exception) {
                // Ignore best-effort cleanup.
            }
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
            val options = appWidgetManager.getAppWidgetOptions(appWidgetId)
            appWidgetManager.updateAppWidget(appWidgetId, buildViews(context, appWidgetId, options))
        }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetId: Int,
        newOptions: Bundle,
    ) {
        appWidgetManager.updateAppWidget(appWidgetId, buildViews(context, appWidgetId, newOptions))
    }

    private fun buildViews(context: Context, widgetId: Int, options: Bundle?): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_course_planner)

        fun openDate(viewId: Int, slot: Int, timestamp: Long) {
            if (timestamp < 0L || timestamp > 4_102_444_800_000L) return
            val intent = Intent(context, MainActivity::class.java).apply {
                action = "com.courseplanner.desktop.WIDGET_OPEN"
                putExtra("dateMillis", timestamp)
                addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            }
            views.setOnClickPendingIntent(
                viewId,
                PendingIntent.getActivity(
                    context,
                    widgetId * 16 + slot,
                    intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                ),
            )
        }

        fun openPage(viewId: Int, slot: Int, page: String) {
            val intent = Intent(context, MainActivity::class.java).apply {
                action = "com.courseplanner.desktop.WIDGET_OPEN_PAGE"
                putExtra("page", page)
                addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            }
            views.setOnClickPendingIntent(
                viewId,
                PendingIntent.getActivity(
                    context,
                    widgetId * 16 + slot,
                    intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                ),
            )
        }

        val launchIntent = Intent(context, MainActivity::class.java)
        val launchPending = PendingIntent.getActivity(
            context,
            widgetId * 16,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        views.setOnClickPendingIntent(R.id.widget_root, launchPending)

        val refresh = Intent(context, CoursePlannerWidgetProvider::class.java).apply {
            action = AppWidgetManager.ACTION_APPWIDGET_UPDATE
            putExtra(
                AppWidgetManager.EXTRA_APPWIDGET_IDS,
                AppWidgetManager.getInstance(context)
                    .getAppWidgetIds(ComponentName(context, CoursePlannerWidgetProvider::class.java)),
            )
        }
        views.setOnClickPendingIntent(
            R.id.widget_refresh,
            PendingIntent.getBroadcast(
                context,
                0,
                refresh,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            ),
        )

        val rawSnapshot = readSnapshot(context)
        val snapshot = rawSnapshot?.let { currentSnapshot(context, it) }

        val palette = resolvePalette(context, snapshot)
        applyPalette(views, palette)

        val minHeightDp = options?.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 200) ?: 200
        val compactFromConfig = snapshot?.optBoolean("compact", false) ?: false
        val isCompact = compactFromConfig || minHeightDp in 1..155

        if (snapshot == null || isStale(context, snapshot)) {
            views.setTextViewText(R.id.widget_title, context.getString(R.string.widget_title))
            views.setTextViewText(R.id.widget_semester, "")
            views.setTextViewText(
                R.id.widget_next_label,
                context.getString(if (snapshot == null) R.string.widget_empty else R.string.widget_stale),
            )
            views.setTextViewText(R.id.widget_next_title, "")
            views.setTextViewText(R.id.widget_next_meta, "")
            views.setViewVisibility(R.id.widget_later, View.GONE)
            views.setViewVisibility(R.id.widget_later_second, View.GONE)
            views.setViewVisibility(R.id.widget_todo_section, View.GONE)
            return views
        }

        views.setTextViewText(R.id.widget_title, context.getString(R.string.widget_title))
        views.setTextViewText(R.id.widget_semester, snapshot.optString("semester", ""))

        val isFutureFallback = snapshot.optBoolean("isFutureFallback", false)
        val next = snapshot.optJSONObject("next")
        if (next == null) {
            views.setTextViewText(R.id.widget_next_label, context.getString(R.string.widget_next))
            views.setTextViewText(R.id.widget_next_title, context.getString(R.string.widget_no_more))
            views.setTextViewText(R.id.widget_next_meta, "")
        } else {
            openDate(R.id.widget_schedule_card, 1, next.optLong("startMillis", -1))
            openDate(R.id.widget_next_title, 1, next.optLong("startMillis", -1))
            openDate(R.id.widget_next_meta, 1, next.optLong("startMillis", -1))
            views.setTextViewText(
                R.id.widget_next_label,
                context.getString(if (isFutureFallback) R.string.widget_upcoming else R.string.widget_next),
            )
            views.setTextViewText(R.id.widget_next_title, next.optString("title", ""))
            val allDay = next.optBoolean("allDay", false)
            val datePrefix = if (isFutureFallback) next.optString("dateLabel", "") else ""
            val timePart = if (allDay) context.getString(R.string.widget_all_day) else next.optString("time", "")
            val timeCombined = if (datePrefix.isNotBlank()) "$datePrefix · $timePart" else timePart
            val location = next.optString("location", "")
            views.setTextViewText(
                R.id.widget_next_meta,
                if (location.isBlank()) timeCombined else "$timeCombined · $location",
            )
        }

        val later = snapshot.optJSONArray("later")
        val laterViews = intArrayOf(R.id.widget_later, R.id.widget_later_second)
        for (index in laterViews.indices) {
            val item = later?.optJSONObject(index)
            val viewId = laterViews[index]
            if (item == null) {
                views.setViewVisibility(viewId, View.GONE)
                continue
            }
            val allDay = item.optBoolean("allDay", false)
            val datePrefix = if (isFutureFallback) item.optString("dateLabel", "") else ""
            val timePart = if (allDay) context.getString(R.string.widget_all_day) else item.optString("time", "")
            val labelTime = if (datePrefix.isNotBlank()) "$datePrefix $timePart" else timePart
            views.setTextViewText(viewId, "$labelTime  ${item.optString("title", "")}")
            views.setViewVisibility(viewId, View.VISIBLE)
            openDate(viewId, 2 + index, item.optLong("startMillis", -1))
        }

        if (isCompact) {
            views.setViewVisibility(R.id.widget_todo_section, View.GONE)
        } else {
            views.setViewVisibility(R.id.widget_todo_section, View.VISIBLE)
            openPage(R.id.widget_todo_section, 6, "canvas")
            views.setTextViewText(R.id.widget_todo_header, context.getString(R.string.widget_todo_header))
            val todos = snapshot.optJSONArray("visibleTodos")
            val todoViews = intArrayOf(R.id.widget_deadline, R.id.widget_todo_second, R.id.widget_todo_third)
            var shown = 0
            for (index in todoViews.indices) {
                val item = todos?.optJSONObject(index)
                val viewId = todoViews[index]
                if (item == null) {
                    views.setViewVisibility(viewId, View.GONE)
                    continue
                }
                shown += 1
                val missed = item.optBoolean("missed", false)
                val title = item.optString("title", "")
                val time = item.optString("time", "")
                val prefix = if (missed) "${context.getString(R.string.widget_missed)} · " else "• "
                val line = if (time.isNotBlank()) "$prefix$title · $time" else "$prefix$title"
                views.setTextViewText(viewId, line)
                views.setTextColor(viewId, if (missed) palette.error else palette.body)
                views.setViewVisibility(viewId, View.VISIBLE)
                openPage(viewId, 7 + index, "canvas")
            }
            views.setViewVisibility(R.id.widget_todo_empty, if (shown == 0) View.VISIBLE else View.GONE)
        }

        return views
    }

    private data class WidgetPalette(
        val surface: Int?,
        val card: Int?,
        val accent: Int,
        val text: Int,
        val body: Int,
        val muted: Int,
        val error: Int,
    )

    private fun parseHex(value: String?): Int? {
        if (value.isNullOrBlank()) return null
        return try {
            Color.parseColor(value)
        } catch (_: Exception) {
            null
        }
    }

    private fun resolvePalette(context: Context, snapshot: JSONObject?): WidgetPalette {
        val defaultAccent = ContextCompat.getColor(context, R.color.widget_accent)
        val defaultText = ContextCompat.getColor(context, R.color.widget_text)
        val defaultBody = ContextCompat.getColor(context, R.color.widget_body)
        val defaultMuted = ContextCompat.getColor(context, R.color.widget_muted)
        val defaultError = ContextCompat.getColor(context, R.color.widget_error)
        val themeObj = snapshot?.optJSONObject("theme") ?: return WidgetPalette(
            surface = null,
            card = null,
            accent = defaultAccent,
            text = defaultText,
            body = defaultBody,
            muted = defaultMuted,
            error = defaultError,
        )
        return WidgetPalette(
            surface = parseHex(themeObj.optString("surface", "")),
            card = parseHex(themeObj.optString("card", "")),
            accent = parseHex(themeObj.optString("primary", "")) ?: defaultAccent,
            text = parseHex(themeObj.optString("onSurface", "")) ?: defaultText,
            body = parseHex(themeObj.optString("body", "")) ?: defaultBody,
            muted = parseHex(themeObj.optString("muted", "")) ?: defaultMuted,
            error = parseHex(themeObj.optString("error", "")) ?: defaultError,
        )
    }

    private fun applyPalette(views: RemoteViews, palette: WidgetPalette) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            palette.surface?.let {
                views.setColorStateList(R.id.widget_root, "setBackgroundTintList", ColorStateList.valueOf(it))
            }
            palette.card?.let {
                val cardTint = ColorStateList.valueOf(it)
                views.setColorStateList(R.id.widget_schedule_card, "setBackgroundTintList", cardTint)
                views.setColorStateList(R.id.widget_todo_section, "setBackgroundTintList", cardTint)
            }
        }
        views.setTextColor(R.id.widget_title, palette.accent)
        views.setTextColor(R.id.widget_refresh, palette.accent)
        views.setTextColor(R.id.widget_next_meta, palette.accent)
        views.setTextColor(R.id.widget_semester, palette.muted)
        views.setTextColor(R.id.widget_next_label, palette.muted)
        views.setTextColor(R.id.widget_todo_header, palette.muted)
        views.setTextColor(R.id.widget_todo_empty, palette.muted)
        views.setTextColor(R.id.widget_next_title, palette.text)
        views.setTextColor(R.id.widget_later, palette.body)
        views.setTextColor(R.id.widget_later_second, palette.body)
    }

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
        return isForecastStale(
            System.currentTimeMillis(),
            timestamp,
            snapshot.optLong("validUntil", 0L),
            if (dirty.isFile) dirty.lastModified() else null,
        )
    }

    private fun currentSnapshot(context: Context, snapshot: JSONObject): JSONObject {
        if (isStale(context, snapshot)) return snapshot
        val now = System.currentTimeMillis()
        val tomorrow = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
            add(Calendar.DAY_OF_MONTH, 1)
        }.timeInMillis

        val items = snapshot.optJSONArray("candidates")
        if (items != null) {
            val candidates = mutableListOf<JSONObject>()
            for (index in 0 until items.length()) {
                val item = items.optJSONObject(index) ?: continue
                candidates.add(item)
            }
            val todayUpcoming = upcomingItems(
                candidates,
                now,
                tomorrow,
                { it.optLong("startMillis", Long.MAX_VALUE) },
                { it.optLong("endMillis", 0L) },
            )
            if (todayUpcoming.isNotEmpty()) {
                snapshot.put("isFutureFallback", false)
                snapshot.put("next", todayUpcoming.first())
                snapshot.put("later", JSONArray(todayUpcoming.drop(1).take(2)))
            } else {
                val futureUpcoming = futureUpcomingItems(
                    candidates,
                    now,
                    { it.optLong("startMillis", Long.MAX_VALUE) },
                    { it.optLong("endMillis", 0L) },
                )
                snapshot.put("isFutureFallback", futureUpcoming.isNotEmpty())
                snapshot.put("next", futureUpcoming.firstOrNull() ?: JSONObject.NULL)
                snapshot.put("later", JSONArray(futureUpcoming.drop(1).take(2)))
            }
        }

        // Refilter To Do items live according to mode (auto / manual / hybrid) and current clock.
        val mode = snapshot.optString("todoMode", "hybrid")
        val autoDays = snapshot.optInt("todoAutoDays", 7).coerceIn(1, 60)
        val horizonMs = now + autoDays * DAY_MS
        val todosArray = snapshot.optJSONArray("todos") ?: snapshot.optJSONArray("deadlines")
        val filteredTodos = mutableListOf<JSONObject>()
        if (todosArray != null) {
            for (index in 0 until todosArray.length()) {
                val raw = todosArray.optJSONObject(index) ?: continue
                val dueMillis = raw.optLong("dueMillis", -1L)
                val displayMillis = raw.optLong("displayMillis", dueMillis)
                val pinned = raw.optBoolean("pinned", false)
                val missed = dueMillis in 1 until now
                val inAutoWindow = missed || (displayMillis in now..horizonMs)
                val include = when (mode) {
                    "auto" -> inAutoWindow
                    "manual" -> pinned
                    else -> inAutoWindow || pinned
                }
                if (include) {
                    val copy = JSONObject(raw.toString())
                    copy.put("missed", missed)
                    copy.put("_sortMillis", if (displayMillis > 0) displayMillis else Long.MAX_VALUE)
                    filteredTodos.add(copy)
                }
            }
            filteredTodos.sortWith(
                compareByDescending<JSONObject> { it.optBoolean("missed", false) }
                    .thenBy { it.optLong("_sortMillis", Long.MAX_VALUE) }
                    .thenBy { it.optString("title", "") },
            )
        }
        snapshot.put("visibleTodos", JSONArray(filteredTodos.take(3)))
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
