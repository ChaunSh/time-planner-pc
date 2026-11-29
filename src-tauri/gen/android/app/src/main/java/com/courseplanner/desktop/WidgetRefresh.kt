package com.courseplanner.desktop

import android.content.Context
import android.os.Handler
import android.os.Looper

/**
 * While the Tauri app process is alive, poll the shared snapshot file and refresh the home-screen
 * widget as soon as Rust writes a new snapshot. No network or email data is read here.
 */
object WidgetRefresh {
    private const val INTERVAL_MS = 5_000L
    private val handler = Handler(Looper.getMainLooper())
    private var running = false
    private var lastModified = 0L
    private var appContext: Context? = null

    private val poll = object : Runnable {
        override fun run() {
            if (!running) return
            val context = appContext ?: return
            val snapshot = CoursePlannerWidgetProvider.snapshotFiles(context)
                .filter { it.isFile }
                .maxByOrNull { it.lastModified() }
            if (snapshot != null && snapshot.lastModified() != lastModified) {
                lastModified = snapshot.lastModified()
                CoursePlannerWidgetProvider.refreshAll(context)
            }
            handler.postDelayed(this, INTERVAL_MS)
        }
    }

    fun start(context: Context) {
        appContext = context.applicationContext
        if (running) return
        running = true
        handler.post(poll)
    }

    fun stop() {
        running = false
        handler.removeCallbacks(poll)
    }
}
