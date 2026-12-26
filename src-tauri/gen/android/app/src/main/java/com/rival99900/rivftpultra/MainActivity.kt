package com.rival99900.rivftpultra

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private var page: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The app is dark at the top and at the bottom, whatever the theme.
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = false
      isAppearanceLightNavigationBars = false
    }
    // The page stays clear of the system bars, the camera and the keyboard.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val around = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      view.setPadding(around.left, around.top, around.right, around.bottom)
      WindowInsetsCompat.CONSUMED
    }
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val view = page ?: return moveBack()
        view.evaluateJavascript("window.rivBack ? window.rivBack() : false") { done ->
          if (done != "true") moveBack()
        }
      }
    })
  }

  /** Leaves the app open behind, so the transfers go on. */
  private fun moveBack() {
    moveTaskToBack(true)
  }

  @SuppressLint("JavascriptInterface")
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView
    webView.addJavascriptInterface(Phone(), "RivPhone")
  }

  override fun onResume() {
    super.onResume()
    page?.evaluateJavascript("window.rivResume && window.rivResume()", null)
  }

  override fun onRequestPermissionsResult(code: Int, names: Array<out String>, results: IntArray) {
    super.onRequestPermissionsResult(code, names, results)
    page?.evaluateJavascript("window.rivResume && window.rivResume()", null)
  }

  /** What the page can ask. The other half is in `src/lib/phone.ts`. */
  private inner class Phone {
    private val storage = Manifest.permission.WRITE_EXTERNAL_STORAGE

    @JavascriptInterface
    fun filesAllowed(): Boolean =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.isExternalStorageManager()
      else checkSelfPermission(storage) == PackageManager.PERMISSION_GRANTED

    @JavascriptInterface
    fun allowFiles() = runOnUiThread {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
        requestPermissions(arrayOf(storage, Manifest.permission.READ_EXTERNAL_STORAGE), 1)
        return@runOnUiThread
      }
      val mine = Uri.parse("package:$packageName")
      try {
        startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, mine))
      } catch (_: Exception) {
        // Some phones only have the list of all the apps.
        startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
      }
    }

    /** A phone that falls asleep cuts its connections. */
    @JavascriptInterface
    fun keepAwake(on: Boolean) = runOnUiThread {
      val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
      if (on) window.addFlags(flag) else window.clearFlags(flag)
    }
  }
}
