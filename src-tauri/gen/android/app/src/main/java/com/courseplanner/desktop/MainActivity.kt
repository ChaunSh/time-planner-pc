package com.courseplanner.desktop

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    WidgetRefresh.start(applicationContext)
  }

  override fun onDestroy() {
    WidgetRefresh.stop()
    super.onDestroy()
  }
}
