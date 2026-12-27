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
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlin.concurrent.thread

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

  /** Tells the page how far an update is: 0 to 100, "ready", or the reason of a failure. */
  private fun tellUpdate(news: String) = runOnUiThread {
    page?.evaluateJavascript("window.rivUpdate && window.rivUpdate('$news')", null)
  }

  /**
   * Downloads the APK of a release and gives it to Android, which refuses any file that is not
   * signed with the same key as this app.
   */
  private fun fetchUpdate(address: String, sum: String) {
    val file = File(cacheDir, "update.apk")
    val link = URL(address).openConnection() as HttpURLConnection
    link.connectTimeout = 20_000
    link.readTimeout = 30_000
    val digest = MessageDigest.getInstance("SHA-256")
    try {
      if (link.responseCode != HttpURLConnection.HTTP_OK) throw Exception("HTTP ${link.responseCode}")
      val size = link.contentLengthLong
      link.inputStream.use { from ->
        file.outputStream().use { to ->
          val chunk = ByteArray(128 * 1024)
          var done = 0L
          var last = -1L
          while (true) {
            val count = from.read(chunk)
            if (count < 0) break
            to.write(chunk, 0, count)
            digest.update(chunk, 0, count)
            done += count
            val percent = if (size > 0) done * 100 / size else 0
            if (percent != last) tellUpdate(percent.toString())
            last = percent
          }
        }
      }
    } finally {
      link.disconnect()
    }
    if (digest.digest().joinToString("") { "%02x".format(it) } != sum) {
      file.delete()
      throw Exception("the file is damaged")
    }
    val place = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
    startActivity(
      Intent(Intent.ACTION_VIEW)
        .setDataAndType(place, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    )
    tellUpdate("ready")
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

    /** Only a file of our own releases, with its SHA-256. */
    @JavascriptInterface
    fun update(address: String, sum: String) {
      val ours = "https://github.com/Rival99900/RivFTPUltra/releases/download/"
      if (!address.startsWith(ours) || !address.endsWith(".apk")) return tellUpdate("failed")
      thread {
        try {
          fetchUpdate(address, sum.lowercase())
        } catch (error: Exception) {
          tellUpdate("failed: " + (error.message ?: "").replace(Regex("[^A-Za-z0-9 .:_-]"), " "))
        }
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
