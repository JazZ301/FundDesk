package app.funddesk.mobile

import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowCompat

class MainActivity : TauriActivity() {
  private var webView: WebView? = null
  private var darkTheme = false

  override fun onCreate(savedInstanceState: Bundle?) {
    darkTheme = when (nativePreferences().getString("theme", null)) {
      "dark" -> true
      "light" -> false
      else -> systemUsesDarkTheme()
    }
    super.onCreate(savedInstanceState)
    applySystemBars()
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    this.webView = webView
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      webView.settings.setAlgorithmicDarkeningAllowed(false)
    } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      @Suppress("DEPRECATION")
      webView.settings.forceDark = WebSettings.FORCE_DARK_OFF
    }
    webView.addJavascriptInterface(ThemeBridge(), "FundDeskNative")
  }

  private fun applySystemBars() {
    window.setBackgroundDrawable(
      ColorDrawable(Color.parseColor(if (darkTheme) "#071725" else "#f3f5fb"))
    )
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
      val style = if (darkTheme) {
        SystemBarStyle.dark(Color.TRANSPARENT)
      } else {
        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
      }
      enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
    } else {
      WindowCompat.setDecorFitsSystemWindows(window, true)
      val barColor = Color.parseColor(if (darkTheme) "#071725" else "#f3f5fb")
      @Suppress("DEPRECATION")
      window.statusBarColor = barColor
      @Suppress("DEPRECATION")
      window.navigationBarColor = barColor
    }
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = !darkTheme
      isAppearanceLightNavigationBars = !darkTheme
    }
  }

  private fun nativePreferences() =
    getSharedPreferences("funddesk.mobile.native", MODE_PRIVATE)

  private fun systemUsesDarkTheme() =
    (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
      Configuration.UI_MODE_NIGHT_YES

  inner class ThemeBridge {
    @JavascriptInterface
    fun setTheme(theme: String) {
      runOnUiThread {
        val nextDark = theme == "dark"
        nativePreferences().edit().putString("theme", if (nextDark) "dark" else "light").apply()
        if (nextDark == darkTheme && webView != null) return@runOnUiThread
        darkTheme = nextDark
        applySystemBars()
        webView?.requestApplyInsets()
      }
    }

    @JavascriptInterface
    fun restartApp() {
      runOnUiThread {
        recreate()
      }
    }
  }
}
