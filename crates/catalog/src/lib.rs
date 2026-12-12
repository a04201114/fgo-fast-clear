//! The only network entry point. Every remote path is a public Atlas Academy GET.
use anyhow::{bail, ensure, Context, Result};
use fgo_domain::*;
use fgo_storage::Store;
use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::BTreeMap,
    io::{BufReader, Read},
    time::Duration,
};

pub const EXPORTS: [&str; 13] = [
    "nice_servant",
    "nice_equip",
    "nice_mystic_code",
    "nice_event",
    "nice_war",
    "nice_item",
    "nice_trait",
    "NiceClassRelation",
    "NiceClassAttackRate",
    "NiceAttributeRelation",
    "NiceCard",
    "NiceSvtGrailCost",
    "NiceConstant",
];

pub trait PublicSource {
    fn open(&self, path: &str) -> Result<Box<dyn Read + '_>>;
}
pub struct Atlas {
    agent: reqwest::blocking::Client,
}
impl Default for Atlas {
    fn default() -> Self {
        Self {
            agent: reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(120))
                .user_agent("fgo-fast-clear/0.1")
                .build()
                .expect("initialize Atlas HTTPS client"),
        }
    }
}
impl PublicSource for Atlas {
    fn open(&self, path: &str) -> Result<Box<dyn Read + '_>> {
        let response = self
            .agent
            .get(format!("https://api.atlasacademy.io{path}"))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .with_context(|| format!("public Atlas GET {path}"))?;
        Ok(Box::new(response))
    }
}
fn read<T: DeserializeOwned>(source: &impl PublicSource, path: &str) -> Result<T> {
    let reader =
        BufReader::with_capacity(131072, source.open(path).with_context(|| path.to_owned())?);
    serde_json::from_reader(reader).with_context(|| format!("decoding Atlas {path}"))
}
pub fn manifest(source: &impl PublicSource, region: Region) -> Result<Version> {
    let info: BTreeMap<String, Version> = read(source, "/info")?;
    let v = info
        .get(region.code())
        .context("region missing from Atlas /info")?;
    ensure!(
        !v.hash.is_empty() && v.timestamp > 0,
        "invalid regional version in /info"
    );
    Ok(v.clone())
}
fn export<T: DeserializeOwned>(s: &impl PublicSource, r: Region, name: &str) -> Result<T> {
    read(s, &format!("/export/{}/{name}.json", r.code()))
}
fn index<T: DeserializeOwned>(
    s: &impl PublicSource,
    r: Region,
    name: &str,
    id: impl Fn(&T) -> Id,
) -> Result<Index<T>> {
    let rows: Vec<T> = export(s, r, name)?;
    let mut result = Index::new();
    for row in rows {
        let key = id(&row);
        ensure!(
            result.insert(key, row).is_none(),
            "duplicate {name} master ID {key}"
        );
    }
    Ok(result)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    Updated,
    Unchanged,
}
pub fn refresh(store: &mut Store, source: &impl PublicSource, region: Region) -> Result<Refresh> {
    let previous = store.version(region)?;
    let version = manifest(source, region)?;
    if previous.as_ref() == Some(&version) && store.has_current_projection(region, &version)? {
        return Ok(Refresh::Unchanged);
    }
    let data = GameData {
        region,
        version,
        servants: index(source, region, "nice_servant", |s: &Servant| s.id)?,
        equips: index(source, region, "nice_equip", |e: &Equip| e.id)?,
        mystic_codes: index(source, region, "nice_mystic_code", |c: &MysticCode| c.id)?,
        events: index(source, region, "nice_event", |e: &Event| e.id)?,
        wars: index(source, region, "nice_war", |w: &War| w.id)?,
        items: index(source, region, "nice_item", |i: &Named| i.id)?,
        traits: export(source, region, "nice_trait")?,
        constants: Constants {
            class_relation: export(source, region, "NiceClassRelation")?,
            class_attack: export(source, region, "NiceClassAttackRate")?,
            attribute_relation: export(source, region, "NiceAttributeRelation")?,
            cards: export(source, region, "NiceCard")?,
            grail_cost: export(source, region, "NiceSvtGrailCost")?,
            values: export(source, region, "NiceConstant")?,
        },
    };
    ensure!(
        manifest(source, region)? == data.version,
        "Atlas data changed during download; retry refresh"
    );
    store.publish(&data, previous.as_ref())?;
    Ok(Refresh::Updated)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PhaseResponse {
    #[serde(flatten)]
    quest: Quest,
    phase: u32,
    enemy_hash: Option<String>,
    stages: Vec<Stage>,
    drops: Vec<DropSample>,
}
fn enemy_fallback_regions(region: Region) -> &'static [Region] {
    match region {
        Region::JP => &[],
        Region::NA => &[Region::JP],
        Region::TW | Region::CN | Region::KR => &[Region::JP, Region::NA],
    }
}
fn has_enemy_roster(stages: &[Stage]) -> bool {
    !stages.is_empty()
        && stages.iter().enumerate().all(|(index, stage)| {
            stage.wave as usize == index + 1
                && !stage.enemies.is_empty()
                && stage.enemies.iter().all(|enemy| {
                    enemy.hp > 0
                        && !enemy.svt.class_name.is_empty()
                        && !enemy.svt.attribute.is_empty()
                })
        })
}
pub fn has_complete_enemies(stages: &[Stage]) -> bool {
    has_enemy_roster(stages)
        && stages.iter().all(|stage| {
            stage
                .enemies
                .iter()
                .all(|enemy| enemy.server_mod.as_ref().and_then(|m| m.td_rate).is_some())
        })
}
fn load_fallback_phase(
    store: &Store,
    source: &impl PublicSource,
    fallback_region: Region,
    quest: Id,
    phase: u32,
    allow_cache: bool,
) -> Option<(Option<String>, Vec<Stage>)> {
    if allow_cache {
        if let Ok(Some(version)) = store.version(fallback_region) {
            if let Ok(Some(cached)) = store.phase(fallback_region, &version, quest, phase) {
                if has_complete_enemies(&cached.stages) {
                    return Some((cached.enemy_hash, cached.stages));
                }
            }
        }
    }
    let path = format!("/nice/{}/quest/{quest}/{phase}", fallback_region.code());
    let data: PhaseResponse = read(source, &path).ok()?;
    if data.quest.id != quest || data.phase != phase {
        return None;
    }
    Some((data.enemy_hash, data.stages))
}
fn enrich_enemies(
    store: &Store,
    source: &impl PublicSource,
    snapshot: &mut QuestSnapshot,
    allow_cache: bool,
) -> bool {
    if has_complete_enemies(&snapshot.stages) {
        return false;
    }
    let mut partial: Option<(Region, Option<String>, Vec<Stage>)> = None;
    for &fallback_region in enemy_fallback_regions(snapshot.region) {
        let Some((enemy_hash, stages)) = load_fallback_phase(
            store,
            source,
            fallback_region,
            snapshot.quest.id,
            snapshot.phase,
            allow_cache,
        ) else {
            continue;
        };
        if has_complete_enemies(&stages) {
            snapshot.stages = stages;
            snapshot.enemy_hash = enemy_hash.or_else(|| snapshot.enemy_hash.take());
            snapshot.enemy_source_region = Some(fallback_region);
            return true;
        }
        if partial.is_none() && !has_enemy_roster(&snapshot.stages) && has_enemy_roster(&stages) {
            partial = Some((fallback_region, enemy_hash, stages));
        }
    }
    if let Some((fallback_region, enemy_hash, stages)) = partial {
        snapshot.stages = stages;
        snapshot.enemy_hash = enemy_hash.or_else(|| snapshot.enemy_hash.take());
        snapshot.enemy_source_region = Some(fallback_region);
        return true;
    }
    false
}
pub fn quest_phase(
    store: &Store,
    source: &impl PublicSource,
    region: Region,
    quest: Id,
    phase: u32,
) -> Result<QuestSnapshot> {
    let version = store
        .version(region)?
        .context("refresh this region before loading a phase")?;
    if let Some(mut hit) = store.phase(region, &version, quest, phase)? {
        if has_complete_enemies(&hit.stages) || enemy_fallback_regions(region).is_empty() {
            return Ok(hit);
        }
        if enrich_enemies(store, source, &mut hit, true) {
            store.save_phase(&hit)?;
        }
        return Ok(hit);
    }
    download_phase(store, source, region, quest, phase, version, true)
}
/// Refresh the selected upstream enemy hash and drop samples even within one master-data revision.
pub fn refresh_phase(
    store: &Store,
    source: &impl PublicSource,
    region: Region,
    quest: Id,
    phase: u32,
) -> Result<QuestSnapshot> {
    let version = store
        .version(region)?
        .context("refresh this region before loading a phase")?;
    download_phase(store, source, region, quest, phase, version, false)
}
fn download_phase(
    store: &Store,
    source: &impl PublicSource,
    region: Region,
    quest: Id,
    phase: u32,
    version: Version,
    allow_fallback_cache: bool,
) -> Result<QuestSnapshot> {
    if manifest(source, region)? != version {
        bail!("regional catalog is stale; refresh before loading this quest")
    }
    let path = format!("/nice/{}/quest/{quest}/{phase}", region.code());
    let data: PhaseResponse = read(source, &path)?;
    ensure!(
        data.quest.id == quest && data.phase == phase,
        "wrong phase returned by {path}"
    );
    ensure!(
        manifest(source, region)? == version,
        "Atlas changed while loading this phase"
    );
    let mut snapshot = QuestSnapshot {
        region,
        version,
        quest: data.quest,
        phase: data.phase,
        enemy_hash: data.enemy_hash,
        enemy_source_region: None,
        stages: data.stages,
        drops: data.drops,
    };
    enrich_enemies(store, source, &mut snapshot, allow_fallback_cache);
    store.save_phase(&snapshot)?;
    Ok(snapshot)
}
