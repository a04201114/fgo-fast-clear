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
