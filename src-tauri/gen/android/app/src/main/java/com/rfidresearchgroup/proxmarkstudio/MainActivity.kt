package com.rfidresearchgroup.proxmarkstudio

import android.graphics.Color
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  private var appWebView: WebView? = null

  // Back navigation is handled in JS so the router can decide between going
  // back to the home screen and letting Android finish the activity.
  override val handleBackNavigation: Boolean = false

  override fun onWebViewCreate(webView: WebView) {
    appWebView = webView
    // Register after the base activity so this callback takes precedence over
    // the stock WebView history handler.
    onBackPressedDispatcher.addCallback(this, backCallback)
  }

  private val backCallback = object : OnBackPressedCallback(true) {
    override fun handleOnBackPressed() {
      val webView = appWebView
      if (webView == null) {
        finishFromBack()
        return
      }
      webView.evaluateJavascript(
        "window.__pm3HandleBack ? window.__pm3HandleBack() : false",
      ) { handled ->
        // The page reports whether it consumed the press. Anything else
        // (home screen, missing handler) falls through to Android.
        if (handled != "true") finishFromBack()
      }
    }

    private fun finishFromBack() {
      // Finish directly instead of delegating to onBackPressed(): the base
      // activity also registers a WebView history callback, which would walk
      // the tab history instead of closing the app.
      this@MainActivity.finish()
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    // The app is always dark. Force light status/navigation bar icons so the
    // clock and battery stay readable above the WebView.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)

  }
}
