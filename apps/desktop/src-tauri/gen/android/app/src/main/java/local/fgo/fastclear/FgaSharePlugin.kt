package local.fgo.fastclear

import android.app.Activity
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

@TauriPlugin
class FgaSharePlugin(private val activity: Activity) : Plugin(activity) {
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
