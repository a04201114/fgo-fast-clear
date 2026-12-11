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
    region_confirmed: bool,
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
    previous: Option<i64>,
    snapshot: PlayerSnapshot,
    summary: Value,
}

struct Pending {
    id: u32,
    format: Format,
    deadline: std::time::Instant,
    _timer: std::sync::mpsc::Sender<()>,
    reading: bool,
    parsing: bool,
    draft: Option<Draft>,
    staged: Option<(Zeroizing<Vec<u8>>, Value)>,
}

#[derive(Clone, Default)]
pub(crate) struct Drafts(Arc<Mutex<Option<Pending>>>);

impl Drafts {
    fn start(&self, format: Format, ttl: Duration) -> Reply<u32> {
        use std::sync::{atomic::AtomicU32, mpsc};
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let deadline = std::time::Instant::now() + ttl;
        let (tx, rx) = mpsc::channel();
        let mut slot = self.0.lock().map_err(error)?;
        if slot.is_some() {
            return Err("已有匯入進行中".into());
        }
        let state = Arc::downgrade(&self.0);
        std::thread::Builder::new()
            .name("box-expiry".into())
            .spawn(move || {
                if matches!(
                    rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    if let Some(state) = state.upgrade() {
                        Drafts(state).discard(id);
                    }
                }
            })
            .map_err(|_| "無法啟動匯入")?;
        *slot = Some(Pending {
            id,
            deadline,
            format,
            _timer: tx,
            reading: false,
            parsing: false,
            draft: None,
            staged: None,
        });
        Ok(id)
    }
    pub(crate) fn claim(&self, id: u32) -> Reply<()> {
        let mut slot = self.0.lock().map_err(error)?;
        let s = slot
            .as_mut()
            .filter(|s| s.valid(id) && !s.reading && !s.parsing && s.staged.is_none())
            .ok_or("匯入已取消或已接收")?;
        s.reading = true;
        Ok(())
    }
    pub(crate) fn active(&self, id: u32) -> bool {
        self.0.lock().is_ok_and(|slot| {
            slot.as_ref()
                .is_some_and(|s| s.valid(id) && s.reading && !s.parsing && s.staged.is_none())
        })
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn stage(&self, id: u32, mut file: impl std::io::Read) -> anyhow::Result<Value> {
        let mut data = Zeroizing::new(Vec::new());
        let mut block = Zeroizing::new(vec![0; 65536]);
        loop {
            ensure!(self.active(id), "import stopped");
            let n = file.read(&mut block)?;
            if n == 0 {
                break;
            }
            ensure!(data.len() + n <= LIMIT, "file too large");
            data.extend_from_slice(&block[..n]);
        }
        drop(file);
        self.stage_bytes(id, data)
    }

    fn stage_bytes(&self, id: u32, data: Zeroizing<Vec<u8>>) -> anyhow::Result<Value> {
        ensure!(self.active(id) && data.len() <= LIMIT, "invalid document");
        let doc: Value = decode_document(&data).map_err(|_| anyhow::anyhow!("invalid document"))?;
        let format = self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|s| s.valid(id))
            .context("inactive")?
            .format;
        let region = |v: &Value| {
            v.as_str()
                .and_then(|s| s.parse::<Region>().ok())
                .context("invalid region")
        };
        let mut meta = match format {
            Format::Chaldea => {
                if doc["box_version"] == 1 {
                    anyhow::bail!("E_WRONG_FORMAT_PORTABLE");
                }
                ensure!(doc["version"] == 4 || doc["version"] == "4", "E_FORMAT");
                let users = doc["users"].as_array().context("invalid users")?;
                ensure!(
                    !users.is_empty() && users.len() <= 1024,
                    "invalid user count"
                );
                let mut accounts = Vec::new();
                for (index, user) in users.iter().enumerate() {
                    ensure!(user.is_object(), "invalid account");
                    let r = user
                        .get("region")
                        .filter(|v| !v.is_null())
                        .map(region)
                        .transpose()?
                        .unwrap_or(Region::JP);
                    accounts.push(json!({"index":index,"region":r,"count":user["servants"].as_object().map_or(0,|m|m.len())}));
                }
                let index = doc
                    .get("curUserKey")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
                    .filter(|i| *i < accounts.len() as u64)
                    .unwrap_or(0);
                json!({"index":index,"accounts":accounts})
            }
            Format::Portable => {
                if (doc["version"] == 4 || doc["version"] == "4") && doc["users"].is_array() {
                    anyhow::bail!("E_WRONG_FORMAT_CHALDEA");
                }
                ensure!(doc["box_version"] == 1, "E_FORMAT");
                json!({"region":region(&doc["region"])?})
            }
            Format::Toplogin => {
                let mut r = doc.get("region").map(region).transpose()?;
                let cache = doc["cache"].as_object().context("missing cache")?;
                let mut fields = Vec::new();
                for key in ["replaced", "updated"] {
                    if let Some(table) = cache.get(key) {
                        if table.get("globalUser").is_some() {
                            ensure!(r.is_none_or(|r| r == Region::NA), "region conflict");
                            r = Some(Region::NA);
                        }
                        for field in ["userSvt", "userSvtStorage", "userItem", "userEquip"] {
                            if table[field].is_array() {
                                fields.push(field);
                            }
                        }
                    }
                }
                ensure!(!fields.is_empty(), "empty cache");
                json!({"region":r,"preview":fields.join(" · ")})
            }
            Format::Manual => anyhow::bail!("unexpected document"),
        };
        meta["size"] = json!(data.len());
        let mut slot = self.0.lock().unwrap();
        let s = slot
            .as_mut()
            .filter(|s| s.valid(id) && s.reading && !s.parsing && s.staged.is_none())
            .context("inactive")?;
        s.reading = false;
        s.staged = Some((data, meta.clone()));
        Ok(meta)
    }
    pub(crate) fn discard(&self, id: u32) {
        if let Ok(mut slot) = self.0.lock() {
            if slot.as_ref().is_some_and(|p| p.id == id) {
                slot.take();
            }
        }
    }
}
impl Pending {
    fn valid(&self, id: u32) -> bool {
        self.id == id && std::time::Instant::now() < self.deadline
    }
}
#[tauri::command]
pub(crate) fn begin_box(drafts: State<'_, Drafts>, format: Format) -> Reply<u32> {
    drafts.start(format, Duration::from_secs(300))
}
#[tauri::command]
pub(crate) fn box_status(drafts: State<'_, Drafts>) -> Reply<Option<Value>> {
    let slot = drafts.0.lock().map_err(error)?;
    Ok(slot.as_ref().filter(|s|s.valid(s.id)).map(|s| {
        json!({
            "id": s.id, "format": s.format, "parsing": s.parsing, "reading": s.reading,
            "remaining": s.deadline.saturating_duration_since(std::time::Instant::now()).as_millis() as u64,
            "meta": s.staged.as_ref().map(|(_,m)|m),
            "preview": s.draft.as_ref().map(|d|&d.summary)
        })
    }))
}
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub(crate) async fn export_portable(db: State<'_, Database>, region: Region) -> Reply<String> {
    using(&db, move |b| {
        let player = b.store.player(region, PROFILE)?.context("尚無 Box")?;
        export_box(&player)
    })
    .await
}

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

fn body<'a>(request: &'a Request<'_>) -> Reply<&'a [u8]> {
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
    Ok(raw)
}

fn draft_id(request: &Request<'_>) -> Reply<u32> {
    request
        .headers()
        .get("x-fgo-draft")
        .and_then(|v| v.to_str().ok())
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| "匯入已取消".into())
}

#[tauri::command]
pub(crate) async fn stage_box(drafts: State<'_, Drafts>, request: Request<'_>) -> Reply<Value> {
    let id = draft_id(&request)?;
    drafts.claim(id)?;
    let state = drafts.inner().clone();
    let result = match body(&request) {
        Ok(bytes) => {
            let data = Zeroizing::new(bytes.to_vec());
            tauri::async_runtime::spawn_blocking(move || {
                state.stage_bytes(id, data).map_err(|e| {
                    let msg = e.to_string();
                    match msg.as_str() {
                        "E_WRONG_FORMAT_CHALDEA" | "E_WRONG_FORMAT_PORTABLE" | "E_FORMAT" => msg,
                        _ => "E5".to_string(),
                    }
                })
            })
            .await
            .map_err(error)?
        }
        Err(e) => Err(e),
    };
    if result.is_err() {
        drafts.discard(id);
    }
    result
}

#[tauri::command]
pub(crate) async fn prepare_box(
    db: State<'_, Database>,
    drafts: State<'_, Drafts>,
    request: Request<'_>,
) -> Reply<Value> {
    let id = draft_id(&request)?;
    let (format, staged) = {
        let mut slot = drafts.0.lock().map_err(error)?;
        let s = slot
            .as_mut()
            .filter(|p| p.valid(id) && !p.parsing && !p.reading)
            .ok_or("匯入已取消或已送出")?;
        s.parsing = true;
        (s.format, s.staged.take())
    };
    let result = prepare(&db, drafts.inner().clone(), &request, id, format, staged).await;
    if result.is_err() {
        drafts.discard(id);
    }
    result
}

async fn prepare(
    db: &Database,
    drafts: Drafts,
    request: &Request<'_>,
    id: u32,
    format: Format,
    staged: Option<(Zeroizing<Vec<u8>>, Value)>,
) -> Reply<Value> {
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let region = header("x-fgo-region")
        .and_then(|r| r.parse().ok())
        .ok_or("請選擇服別")?;
    let user_index = header("x-fgo-account")
        .map(|s| s.parse::<usize>())
        .transpose()
        .map_err(|_| "無效的帳號選擇")?;
    let data = match staged {
        Some((data, _)) => data,
        None => Zeroizing::new(body(request)?.to_vec()),
    };
    using(db, move |b| {
        let q = ImportSelection {
            region,
            profile: PROFILE.into(),
            format,
            user_index,
        };
        let _ = b
            .data(region)
            .map_err(|_| anyhow::anyhow!("E_CATALOG_MISSING"))?;
        let snapshot = b.project_box(&q, &data).map_err(|e| {
            let msg = e.to_string();
            let code = match msg.as_str() {
                "E_REGION_MISMATCH" | "E_EMPTY_BOX" | "E_MYSTIC_CODE" | "E_CE_TRAINING"
                | "E_SERVANT_TRAINING" | "E_FORMAT" | "E_PARSE" => msg.as_str(),
                _ => "E5",
            };
            anyhow::anyhow!("{code}")
        })?;
        drop(data);
        let current = b.store.latest_player(region, PROFILE)?;
        // Match identical copies first. Reordering cards must not count as training.
        let mut old = BTreeMap::<Id, Vec<_>>::new();
        if let Some((_, p)) = &current {
            for unit in p.servants.values() {
                old.entry(unit.card.id).or_default().push(unit);
            }
        }
        let mut unmatched = Vec::new();
        for unit in snapshot.servants.values() {
            let copies = old.entry(unit.card.id).or_default();
            if let Some(i) = copies.iter().position(|x| *x == unit) {
                copies.swap_remove(i);
            } else {
                unmatched.push(unit.card.id);
            }
        }
        let mut changed = 0;
        for id in &unmatched {
            if old.get_mut(id).and_then(Vec::pop).is_some() {
                changed += 1;
            }
        }
        let added = unmatched.len() - changed;
        let removed: usize = old.values().map(Vec::len).sum();
        let previous = current.map(|(rev, _)| rev);
        let summary = json!({
            "id": id, "previous": previous, "region": region,
            "added": added, "changed": changed, "removed": removed,
            "servants": snapshot.servants.len(),
            "equips": snapshot.equips.len(), "items": snapshot.items.len()
        });
        let mut slot = drafts
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("匯入狀態無法使用"))?;
        let s = slot
            .as_mut()
            .filter(|p| p.valid(id))
            .context("匯入已取消")?;
        s.draft = Some(Draft {
            previous,
            snapshot,
            summary: summary.clone(),
        });
        Ok(summary)
    })
    .await
}

#[tauri::command]
pub(crate) async fn commit_box(
    db: State<'_, Database>,
    drafts: State<'_, Drafts>,
    id: u32,
) -> Reply<i64> {
    let draft = {
        let mut slot = drafts.0.lock().map_err(error)?;
        slot.as_mut()
            .filter(|p| p.valid(id))
            .and_then(|p| p.draft.take())
            .ok_or("匯入預覽已失效")?
    };
    let active = drafts.inner().clone();
    let result = using(&db, move |b| {
        b.store
            .commit_import(&draft.snapshot, Some(draft.previous), || {
                active
                    .0
                    .lock()
                    .is_ok_and(|s| s.as_ref().is_some_and(|p| p.valid(id)))
            })
    })
    .await;
    drafts.discard(id);
    result.map_err(|_| "匯入已停止或 Box 已變更".into())
}

#[tauri::command]
pub(crate) fn discard_box(drafts: State<'_, Drafts>, id: u32) {
    drafts.discard(id);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saf_staging_is_single_use_and_metadata_has_no_free_text() {
        let state = Drafts::default();
        let id = state
            .start(Format::Chaldea, Duration::from_secs(5))
            .unwrap();
        let input = br#"{"version":4,"users":[{"name":"synthetic-secret","region":"JP"}]}"#;
        state.claim(id).unwrap();
        assert!(state.claim(id).is_err());
        let meta = state.stage(id, input.as_slice()).unwrap();
        assert!(!meta.to_string().contains("synthetic-secret"));
        assert!(state.stage(id, input.as_slice()).is_err());
        state.discard(id);
        assert!(!state.active(id));
    }
    #[test]
    fn chaldea_2_6_2_staging_handles_bom_lowercase_region_null_region_and_string_index() {
        let state = Drafts::default();
        let id = state
            .start(Format::Chaldea, Duration::from_secs(5))
            .unwrap();
        let mut input = b"\xef\xbb\xbf".to_vec();
        input.extend_from_slice(
            br#"{"version":4,"appVer":"2.6.2","curUserKey":"1","users":[{"region":"tw","servants":{"1":{}}},{"region":null,"servants":{}}]}"#,
        );
        state.claim(id).unwrap();
        let meta = state.stage(id, input.as_slice()).unwrap();
        assert_eq!(meta["index"], 1);
        assert_eq!(meta["accounts"][0]["region"], "TW");
        assert_eq!(meta["accounts"][1]["region"], "JP");
        state.discard(id);
    }
    #[test]
    fn expired_or_cancelled_drafts_cannot_replace_newer_imports() {
        let drafts = Drafts::default();
        let first = drafts
            .start(Format::Portable, Duration::from_millis(20))
            .unwrap();
        assert!(drafts
            .start(Format::Manual, Duration::from_secs(1))
            .is_err());
        let until = std::time::Instant::now() + Duration::from_secs(3);
        while drafts.0.lock().unwrap().is_some() {
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        let next = drafts
            .start(Format::Portable, Duration::from_secs(1))
            .unwrap();
        drafts.discard(first);
        assert!(drafts.0.lock().unwrap().as_ref().unwrap().valid(next));
        drafts.discard(next);
        assert!(drafts.0.lock().unwrap().is_none());
    }
}
