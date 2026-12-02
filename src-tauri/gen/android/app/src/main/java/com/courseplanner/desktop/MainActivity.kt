package com.courseplanner.desktop

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.journeyapps.barcodescanner.ScanOptions

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    WidgetNavigation.capture(intent)
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    AndroidSystemBridge.attachActivity(this)
    WidgetRefresh.start(applicationContext)
    ReminderScheduler.syncAndSchedule(applicationContext)

    // Keep content clear of status bar, display cutout, gesture navigation bar,
    // and software keyboard across all Android OEMs and WebView versions.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, windowInsets ->
      val insets = windowInsets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(insets.left, insets.top, insets.right, insets.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  fun launchQrScan(onResult: (String?) -> Unit) {
    val startScanner = {
      val options = ScanOptions().apply {
        setDesiredBarcodeFormats(ScanOptions.QR_CODE)
        setCaptureActivity(QrScanActivity::class.java)
        setOrientationLocked(true)
        setBeepEnabled(false)
        setBarcodeImageEnabled(false)
        setPrompt("")
      }
      val scanIntent = options.createScanIntent(this)
      launchActivityForResult(scanIntent) { activityResult ->
        val contents = activityResult?.data?.getStringExtra("SCAN_RESULT")
        onResult(contents?.takeIf { it.isNotBlank() })
      }
    }

    if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
      startScanner()
    } else {
      requestPermissions(arrayOf(Manifest.permission.CAMERA)) { granted ->
        if (granted == true) {
          startScanner()
        } else {
          onResult(null)
        }
      }
    }
  }

  fun requestPostNotifications(onResult: (Boolean) -> Unit) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
      onResult(ReminderScheduler.hasPermission(this))
      return
    }
    if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
      onResult(true)
      return
    }
    requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS)) { granted ->
      val allowed = granted == true || ReminderScheduler.hasPermission(this)
      if (allowed) {
        ReminderScheduler.syncAndSchedule(applicationContext)
      }
      onResult(allowed)
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webView.overScrollMode = View.OVER_SCROLL_NEVER
    webView.isHapticFeedbackEnabled = true
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    WidgetNavigation.capture(intent)
  }

  override fun onDestroy() {
    AndroidSystemBridge.detachActivity(this)
    WidgetRefresh.stop()
    super.onDestroy()
  }
}
