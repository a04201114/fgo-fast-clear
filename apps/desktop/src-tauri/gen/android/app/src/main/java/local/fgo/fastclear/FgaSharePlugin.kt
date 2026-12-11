package local.fgo.fastclear

import android.app.Activity
import android.content.pm.ActivityInfo
import app.tauri.annotation.ActivityCallback
import app.tauri.plugin.JSObject
import androidx.activity.result.ActivityResult
import android.content.ClipData
import android.content.Intent
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File
import java.util.UUID

@InvokeArg
class ShareArgs { lateinit var document: String }

@InvokeArg
class ScreenArgs { var mode: String = "system" }

@TauriPlugin
class FgaSharePlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun screen(invoke: Invoke) {
        val mode = invoke.parseArgs(ScreenArgs::class.java).mode
        activity.runOnUiThread {
            activity.requestedOrientation = when (mode) {
                "portrait" -> ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT
                "landscape" -> ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE
                else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
            }
            (activity as MainActivity).publishInsets()
            invoke.resolve()
        }
    }

    @Command
    fun chooseBox(invoke: Invoke) {
        try {
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                putExtra(Intent.EXTRA_LOCAL_ONLY, true)
            }
            startActivityForResult(invoke, intent, "onBox")
        } catch (_: Exception) {
            invoke.reject("無法選取文件")
        }
    }

    @ActivityCallback
    fun onBox(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        when {
            result.resultCode == Activity.RESULT_CANCELED -> invoke.resolve(JSObject())
            result.resultCode != Activity.RESULT_OK || uri?.scheme != "content" -> invoke.reject("無法存取文件")
            else -> invoke.resolve(JSObject().apply { put("uri", uri.toString()) })
        }
    }

    @Command
    fun share(invoke: Invoke) {
        try {
            val doc = invoke.parseArgs(ShareArgs::class.java).document
            val directory = File(activity.cacheDir, "shared-fga").apply { mkdirs() }
            directory.listFiles()?.filter { System.currentTimeMillis() - it.lastModified() > 86400000 }?.forEach { it.delete() }
            val file = File(directory, "fgo-${UUID.randomUUID()}.fga")
            file.writeText(doc, Charsets.UTF_8)
            val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "application/octet-stream"
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData.newRawUri("FGA", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            activity.startActivity(Intent.createChooser(send, "將 .fga 傳到其他裝置"))
            invoke.resolve()
        } catch (_: Exception) {
            invoke.reject("無法開啟系統分享")
        }
    }
}
