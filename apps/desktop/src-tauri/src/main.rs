#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use fgo_application::*;
use fgo_domain::{Animation, Appearance, GameData, PlayerSnapshot, QuestSnapshot};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State};
#[cfg(test)]
mod ipc_tests;

struct Database(PathBuf);
type Importer = Arc<Mutex<Bridge>>;
type Reply<T> = Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}
async fn using<T: Send + 'static>(
    db: &Database,
    operation: impl FnOnce(&mut Backend) -> anyhow::Result<T> + Send + 'static,
) -> Reply<T> {
    let path = db.0.clone();
    tauri::async_runtime::spawn_blocking(move || operation(&mut Backend::open(path)?))
        .await
        .map_err(error)?
        .map_err(error)
}
#[tauri::command]
async fn catalog_status(db: State<'_, Database>, region: Region) -> Reply<CatalogStatus> {
    using(&db, move |b| b.status(region)).await
}
#[tauri::command]
async fn refresh_catalog(db: State<'_, Database>, region: Region) -> Reply<CatalogStatus> {
    using(&db, move |b| {
        b.refresh(&Atlas::default(), region)?;
        b.status(region)
    })
    .await
}
#[tauri::command]
async fn catalog_data(db: State<'_, Database>, region: Region) -> Reply<GameData> {
    using(&db, move |b| b.data(region)).await
}
#[tauri::command]
async fn quest_phase(
    db: State<'_, Database>,
    region: Region,
    quest: Id,
    phase: u32,
) -> Reply<QuestSnapshot> {
    using(&db, move |b| {
        b.phase(&Atlas::default(), region, quest, phase)
    })
    .await
}
#[tauri::command]
async fn player_snapshot(
    db: State<'_, Database>,
    region: Region,
    profile: String,
) -> Reply<Option<PlayerSnapshot>> {
    using(&db, move |b| b.store.player(region, &profile)).await
}
#[tauri::command]
async fn save_preset(
    db: State<'_, Database>,
    region: Region,
    name: String,
    input: Preset,
) -> Reply<PlayerSnapshot> {
    using(&db, move |b| b.preset(region, &name, &input)).await
}
#[tauri::command]
async fn use_preset(
    db: State<'_, Database>,
    region: Region,
    name: String,
    profile: String,
) -> Reply<i64> {
    using(&db, move |b| b.use_preset(region, &name, &profile)).await
}
#[tauri::command]
async fn set_timing_override(
    db: State<'_, Database>,
    region: Region,
    animation: Animation,
    milliseconds: u32,
) -> Reply<()> {
    using(&db, move |b| {
        b.store.set_timing_override(region, animation, milliseconds)
    })
    .await
}
#[derive(Deserialize)]
struct PreviewInput {
    region: Region,
    profile: String,
    copy: String,
    equip_copy: Option<String>,
    quest: Id,
    phase: u32,
    wave: u32,
    np: Id,
    target: Option<Id>,
    attack_override: Option<u32>,
    appearance: Option<Appearance>,
    #[serde(default)]
    effects: fgo_simulator::Effects,
    #[serde(default)]
    defenses: std::collections::BTreeMap<Id, fgo_simulator::Defense>,
}
#[tauri::command]
async fn preview_np(db: State<'_, Database>, request: PreviewInput) -> Reply<Preview> {
    using(&db, move |b| {
        b.preview_with_appearance(
            &Atlas::default(),
            PreviewRequest {
                region: request.region,
                profile: &request.profile,
                copy: &request.copy,
                equip_copy: request.equip_copy.as_deref(),
                quest: request.quest,
                phase: request.phase,
                wave: request.wave,
                np: request.np,
                target: request.target,
                attack_override: request.attack_override,
                effects: request.effects,
                defenses: request.defenses,
            },
            request.appearance,
        )
    })
    .await
}
#[tauri::command]
async fn check_constraints(
    db: State<'_, Database>,
    region: Region,
    profile: String,
    party: Party,
    rules: Rules,
) -> Reply<Check> {
    using(&db, move |b| {
        b.check_party(region, &profile, &party, &rules)
    })
    .await
}
#[tauri::command]
async fn simulate_plan(db: State<'_, Database>, request: PlanInput) -> Reply<Replay> {
    using(&db, move |b| b.simulate_plan(&Atlas::default(), &request)).await
}
#[tauri::command]
async fn search_plans(db: State<'_, Database>, request: SearchInput) -> Reply<Results> {
    using(&db, move |b| b.search_plans(&Atlas::default(), &request)).await
}
#[tauri::command]
async fn saved_search(
    db: State<'_, Database>,
    region: Region,
    profile: String,
    quest: Id,
    phase: u32,
) -> Reply<Option<serde_json::Value>> {
    using(&db, move |b| b.saved_search(region, &profile, quest, phase)).await
}
#[tauri::command]
async fn compare_bonuses(db: State<'_, Database>, request: SearchInput) -> Reply<Comparison> {
    using(&db, move |b| b.compare_bonuses(&Atlas::default(), &request)).await
}
#[tauri::command]
async fn advise_upgrades(db: State<'_, Database>, request: AdviceInput) -> Reply<AdvisorReport> {
    using(&db, move |b| b.advise_upgrades(&Atlas::default(), &request)).await
}
#[tauri::command]
async fn export_fga(db: State<'_, Database>, request: ExportInput) -> Reply<Export> {
    using(&db, move |b| b.export_fga(&Atlas::default(), &request)).await
}
#[tauri::command]
async fn export_fga_file(db: State<'_, Database>, request: ExportInput) -> Reply<FgaFile> {
    using(&db, move |b| {
        Ok(b.export_fga(&Atlas::default(), &request)?.file)
    })
    .await
}
#[tauri::command]
fn parse_fga(bytes: Vec<u8>) -> Reply<FgaFile> {
    fgo_application::parse_fga(&bytes).map_err(error)
}
#[tauri::command]
async fn export_autoskill(db: State<'_, Database>, request: PlanInput) -> Reply<String> {
    using(&db, move |b| {
        Ok(b.export_fga(
            &Atlas::default(),
            &ExportInput {
                plan: request,
                settings: ExportSettings::default(),
            },
        )?
        .autoskill_cmd)
    })
    .await
}
#[tauri::command]
fn parse_autoskill(command: String) -> Reply<Script> {
    fgo_application::parse_autoskill(&command).map_err(error)
}
#[tauri::command]
async fn import_box(db: State<'_, Database>, request: ImportInput) -> Reply<i64> {
    using(&db, move |b| {
        b.import_selected(&request.selection, &request.bytes)
    })
    .await
}
#[tauri::command]
fn importer_availability() -> Reply<ImportAvailability> {
    import_availability().map_err(error)
}
#[tauri::command]
async fn importer_start(
    db: State<'_, Database>,
    bridge: State<'_, Importer>,
    request: StartInput,
) -> Reply<ImportStatus> {
    let path = db.0.clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        start_importer(&mut *bridge.lock().map_err(error)?, path, request).map_err(error)
    })
    .await
    .map_err(error)?
}
#[tauri::command]
fn importer_status(bridge: State<'_, Importer>) -> Reply<ImportStatus> {
    Ok(bridge.lock().map_err(error)?.status())
}
#[tauri::command]
async fn importer_stop(bridge: State<'_, Importer>) -> Reply<ImportStatus> {
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || Ok(bridge.lock().map_err(error)?.stop()))
        .await
        .map_err(error)?
}
#[tauri::command]
async fn material_lookup(
    db: State<'_, Database>,
    region: Region,
    item: Id,
    candidates: Vec<(Id, u32)>,
) -> Reply<serde_json::Value> {
    using(&db,move|backend|{
        let result=backend.material_lookup(&Atlas::default(),region,item,&candidates)?;
        let matches:Vec<_>=result.matches.into_iter().map(|(quest,phase,yield_)|{
            let rate=match yield_{
                quests::Yield::Known(r)=>serde_json::json!({"numerator":r.numerator.to_string(),"denominator":r.denominator.to_string()}),
                quests::Yield::NoApCost=>serde_json::json!("no_ap_cost"),
                quests::Yield::UnknownSamples=>serde_json::Value::Null
            };
            serde_json::json!({"quest":quest,"phase":phase,"per_ap":rate})
        }).collect();
        Ok(serde_json::json!({"matches":matches,"unknown":result.unknown}))
    }).await
}
#[tauri::command]
async fn list_quests(
    db: State<'_, Database>,
    region: Region,
    now: i64,
) -> Reply<serde_json::Value> {
    using(&db,move|backend|{
        let game=backend.data(region)?;
        let rows=|list:Vec<quests::Listing<'_>>|list.into_iter().map(|entry|{
            serde_json::json!({"quest":entry.quest,"availability":format!("{:?}",entry.availability)})
        }).collect::<Vec<_>>();
        Ok(serde_json::json!({"event":rows(quests::event_quests(&game,now)),"daily":rows(quests::daily_quests(&game,now))}))
    }).await
}
fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .manage(Importer::default())
        .invoke_handler(tauri::generate_handler![
            catalog_status,
            refresh_catalog,
            catalog_data,
            quest_phase,
            player_snapshot,
            save_preset,
            use_preset,
            set_timing_override,
            preview_np,
            check_constraints,
            simulate_plan,
            search_plans,
            saved_search,
            compare_bonuses,
            advise_upgrades,
            export_fga,
            export_fga_file,
            parse_fga,
            export_autoskill,
            parse_autoskill,
            import_box,
            importer_availability,
            importer_start,
            importer_status,
            importer_stop,
            material_lookup,
            list_quests
        ])
}
fn main() {
    register(tauri::Builder::default())
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            app.manage(Database(dir.join("fgo.sqlite3")));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("unable to start FGO Fast Clear");
}
