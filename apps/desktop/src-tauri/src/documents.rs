use super::*;
use anyhow::{ensure, Context};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tauri::ipc::{InvokeBody, Request};
use zeroize::Zeroizing;

const PROFILE: &str = "phone";
const LIMIT: usize = 128 * 1024 * 1024;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    active: Option<Region>,
    regions: BTreeMap<Region, RegionPrefs>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct RegionPrefs {
    quest: Option<Id>,
    phase: Option<u32>,
    favorites: Vec<Id>,
    imported: Option<i64>,
    exports: Vec<(Id, i64)>,
    rules: Rules,
}
#[tauri::command]
pub(crate) async fn get_preferences(db: State<'_, Database>) -> Reply<Preferences> {
    using(&db, |b| {
        Ok(b.store.phone_preferences()?.unwrap_or_default())
    })
    .await
}
#[tauri::command]
pub(crate) async fn set_preferences(db: State<'_, Database>, settings: Preferences) -> Reply<()> {
    using(&db, move |b| b.store.set_phone_preferences(&settings)).await
}

struct Draft {
    id: u32,
    previous: Option<i64>,
    snapshot: PlayerSnapshot,
}

#[derive(Clone, Default)]
pub(crate) struct Drafts(Arc<Mutex<Option<Draft>>>);

#[tauri::command]
pub(crate) async fn picker_catalog(db: State<'_, Database>, region: Region) -> Reply<Value> {
    using(&db, move |b| {
        let g = b.data(region)?;
        let servants: Vec<_> = g.servants.values().map(|s| json!({
            "id": s.id, "name": s.name, "className": s.class_name, "collectionNo": s.collection_no, "face":s.extra_assets.faces.ascension.get("1"),
            "rarity": s.training.rarity, "maxLevel": s.atk_growth.len(),
            "np": s.noble_phantasms.iter().find(|np| np.num.unwrap_or(1) == 1 && np.cond_quest_id == 0).map(|np| np.id)
        })).collect();
        let equips: Vec<_> = g.equips.values().map(|ce| json!({
            "id": ce.id, "name": ce.name, "maxLevel": ce.atk_growth.len(), "collectionNo": ce.collection_no, "face":ce.extra_assets.faces.equip.values().next()
        })).collect();
        let phases: Vec<_> = b.store.cached_phases(region, &g.version)?.into_iter()
            .map(|p| (p.quest.id, p.phase)).collect();
        Ok(json!({"servants": servants, "equips": equips, "items": g.items, "phases": phases,
            "mystic": g.mystic_codes.values().map(|c| json!({"id":c.id,"name":c.name})).collect::<Vec<_>>()}))
    }).await
}

#[tauri::command]
pub(crate) async fn prepare_box(
    db: State<'_, Database>,
    drafts: State<'_, Drafts>,
    request: Request<'_>,
) -> Reply<Value> {
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let region = header("x-fgo-region")
        .and_then(|r| r.parse().ok())
        .ok_or("請選擇服別")?;
    let id = header("x-fgo-draft")
        .and_then(|n| n.parse::<u32>().ok())
        .ok_or("匯入已取消")?;
    let format = match header("x-fgo-format") {
        Some("chaldea") => Format::Chaldea,
        Some("toplogin") => Format::Toplogin,
        Some("manual") => Format::Manual,
        _ => return Err("不支援的 Box 格式".into()),
    };
    let user_index = header("x-fgo-account")
        .map(|s| s.parse::<usize>())
        .transpose()
        .map_err(|_| "無效的帳號選擇")?;
    let raw = match request.body() {
        InvokeBody::Raw(raw) => raw.as_slice(),
        InvokeBody::Json(payload) => payload
            .get("document")
            .and_then(Value::as_str)
            .ok_or("請重新選擇或貼上內容")?
            .as_bytes(),
    };
    if raw.len() > LIMIT {
        return Err("檔案超過 128 MiB".into());
    }
    let data = Zeroizing::new(raw.to_vec());
    let drafts = drafts.inner().clone();
    using(&db, move |b| {
        let q = ImportSelection { region, profile: PROFILE.into(), format, user_index };
        let snapshot = b.project_box(&q, &data).map_err(|_| anyhow::anyhow!("匯入失敗。請確認圖鑑已同步、所選服別與養成欄位正確。"))?;
        drop(data);
        let current = b.store.latest_player(region, PROFILE)?;
        let old = current.as_ref().map(|(_, p)| &p.servants);
        let added = snapshot.servants.keys().filter(|k| old.is_none_or(|m| !m.contains_key(*k))).count();
        let changed = snapshot.servants.iter().filter(|(k, s)| old.and_then(|m| m.get(*k)).is_some_and(|v| v != *s)).count();
        let removed = old.map_or(0, |m| m.keys().filter(|k| !snapshot.servants.contains_key(*k)).count());
        let previous = current.map(|(rev,_)| rev);
        let summary = json!({"id":id,"previous":previous,"region":region,"added":added,"changed":changed,"removed":removed,
          "servants":snapshot.servants.len(),"equips":snapshot.equips.len(),"items":snapshot.items.len()});
        *drafts.0.lock().map_err(|_| anyhow::anyhow!("匯入狀態無法使用"))? = Some(Draft { id, previous, snapshot });
        Ok(summary)
    }).await
}

#[tauri::command]
pub(crate) async fn commit_box(
    db: State<'_, Database>,
    drafts: State<'_, Drafts>,
    id: u32,
) -> Reply<i64> {
    let drafts = drafts.inner().clone();
    using(&db, move |b| {
        let mut pending = drafts
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("匯入狀態無法使用"))?;
        let draft = pending
            .as_ref()
            .filter(|d| d.id == id)
            .context("匯入預覽已失效")?;
        let revision = b
            .store
            .save_player_if_current(&draft.snapshot, draft.previous)?;
        pending.take();
        Ok(revision)
    })
    .await
}

#[tauri::command]
pub(crate) fn discard_box(drafts: State<'_, Drafts>, id: u32) -> Reply<()> {
    let mut pending = drafts.0.lock().map_err(error)?;
    if pending.as_ref().is_some_and(|d| d.id == id) {
        pending.take();
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn restore_box(
    db: State<'_, Database>,
    region: Region,
    previous: i64,
    current: i64,
) -> Reply<i64> {
    using(&db, move |b| {
        ensure!(previous < current, "無效的舊版 Box");
        let p = b
            .store
            .player_at(region, PROFILE, previous)?
            .context("找不到舊版 Box")?;
        b.store.save_player_if_current(&p, Some(current))
    })
    .await
}
