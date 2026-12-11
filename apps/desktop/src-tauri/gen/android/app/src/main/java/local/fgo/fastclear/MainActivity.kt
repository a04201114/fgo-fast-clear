package local.fgo.fastclear

import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.SystemBarStyle
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
    private var browser: WebView? = null
    private var metrics = "[]"

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(SystemBarStyle.dark(0xff0f1220.toInt()), SystemBarStyle.dark(0xff0f1220.toInt()))
        super.onCreate(savedInstanceState)
        val content = findViewById<View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(content) { _, insets ->
            val edges = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            val density = resources.displayMetrics.density
            metrics = listOf(edges.left, edges.top, edges.right, edges.bottom, keyboard)
                .map { it / density }.plus(resources.configuration.fontScale).toString()
            publishInsets()
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(content)
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        browser = webView
        webView.isSaveEnabled = false
        webView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
    }

    fun publishInsets() {
        browser?.evaluateJavascript("window.dispatchEvent(new CustomEvent('fgo-insets',{detail:$metrics}))", null)
    }
}
