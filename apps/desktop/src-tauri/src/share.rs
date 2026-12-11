use super::*;
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    AppHandle, Runtime,
};

struct Share<R: Runtime>(PluginHandle<R>);

pub(crate) fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::<R>::new("fga-share")
        .setup(|app, api| {
            app.manage(Share(api.register_android_plugin(
                "local.fgo.fastclear",
                "FgaSharePlugin",
            )?));
            Ok(())
        })
        .build()
}

#[tauri::command]
pub(crate) async fn share_fga<R: Runtime>(app: AppHandle<R>, file: FgaFile) -> Reply<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let document = serde_json::to_string_pretty(&file).map_err(error)?;
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<()>("share", serde_json::json!({"document":document}))
            .map_err(error)
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub(crate) async fn screen_mode<R: Runtime>(app: AppHandle<R>, mode: String) -> Reply<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Share<R>>()
            .0
            .run_mobile_plugin::<()>("screen", serde_json::json!({"mode":mode}))
            .map_err(error)
    })
    .await
    .map_err(error)?
}

#[derive(Deserialize)]
struct Document {
    uri: Option<tauri::Url>,
}

#[tauri::command]
pub(crate) async fn pick_document<R: Runtime>(
    app: AppHandle<R>,
    id: u32,
) -> Reply<Option<serde_json::Value>> {
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};
    let drafts = app.state::<documents::Drafts>().inner().clone();
    drafts.claim(id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| -> anyhow::Result<_> {
            let doc = app
                .state::<Share<R>>()
                .0
                .run_mobile_plugin::<Document>("chooseBox", serde_json::json!({}))?;
            let Some(uri) = doc.uri else { return Ok(None) };
            anyhow::ensure!(
                uri.scheme() == "content" && drafts.active(id),
                "invalid document"
            );
            let mut options = OpenOptions::new();
            options.read(true);
            let file = app.fs().open(FilePath::Url(uri), options)?;
            // Android SAF document providers (e.g. Downloads, MediaStore, shared folders) can return
            // readable content pipe/proxy FDs whose fstat is not S_IFREG; reject only directories.
            if let Ok(meta) = file.metadata() {
                anyhow::ensure!(!meta.is_dir(), "select a local file");
            }
            Ok(Some(drafts.stage(id, file).map_err(|e| {
                if e.is::<std::io::Error>() {
                    anyhow::anyhow!("E3")
                } else {
                    let msg = e.to_string();
                    match msg.as_str() {
                        "E_WRONG_FORMAT_CHALDEA" | "E_WRONG_FORMAT_PORTABLE" | "E_FORMAT" => {
                            anyhow::anyhow!("{msg}")
                        }
                        _ => anyhow::anyhow!("E5"),
                    }
                }
            })?))
        })();
        if !matches!(result, Ok(Some(_))) {
            drafts.discard(id);
        }
        result.map_err(|e| match e.to_string().as_str() {
            "E5" | "E_WRONG_FORMAT_CHALDEA" | "E_WRONG_FORMAT_PORTABLE" | "E_FORMAT" => {
                e.to_string()
            }
            _ => "E3".to_string(),
        })
    })
    .await
    .map_err(|_| "無法選取檔案")?
}
