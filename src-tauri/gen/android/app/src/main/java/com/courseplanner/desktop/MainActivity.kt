package com.courseplanner.desktop

import android.os.Bundle
import android.content.Intent
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    WidgetNavigation.capture(intent)
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    WidgetRefresh.start(applicationContext)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    WidgetNavigation.capture(intent)
  }

  override fun onDestroy() {
    WidgetRefresh.stop()
    super.onDestroy()
  }
}
