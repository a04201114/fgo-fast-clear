//! Local application entry points shared by the desktop and integration tests.
mod planning;
use anyhow::{ensure, Context, Result};
pub use fgo_catalog::Atlas;
use fgo_catalog::{PublicSource, Refresh};
pub use fgo_domain::Region;
use fgo_domain::*;
use fgo_importer::{manual_box, ManualBox};
pub use fgo_quest as quests;
use fgo_simulator::{Attack, Defense, Effects, WaveResult};
use fgo_storage::Store;
pub use planning::*;
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

pub struct Backend {
    pub store: Store,
}
#[derive(Serialize)]
pub struct CatalogStatus {
    pub region: Region,
    pub planning_ready: bool,
    pub version: Option<Version>,
    pub servants: usize,
    pub equips: usize,
    pub wars: usize,
}
pub struct PreviewRequest<'a> {
    pub region: Region,
    pub profile: &'a str,
    pub copy: &'a str,
    pub equip_copy: Option<&'a str>,
    pub quest: Id,
    pub phase: u32,
    pub wave: u32,
    pub np: Id,
    pub target: Option<Id>,
    /// Optional total ATK including any CE and Fou.
    pub attack_override: Option<u32>,
    pub effects: Effects,
    pub defenses: BTreeMap<Id, Defense>,
}
#[derive(Serialize)]
pub struct Preview {
    pub attack: Field<u32>,
    pub np_level: Field<u32>,
    pub assumptions: Vec<TrainingAssumption>,
    pub appearance: Field<Appearance>,
    pub timing: Timing,
    pub wave: WaveResult,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum TrainingInput {
    ServantLevel,
    FouAtk,
    CraftEssenceLevel,
    NpLevel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TrainingAssumption {
    pub input: TrainingInput,
    pub value: u32,
}
fn training(
    input: TrainingInput,
    stored: &Field<u32>,
    fallback: u32,
    assumptions: &mut Vec<TrainingAssumption>,
) -> u32 {
    let value = stored.value().copied().unwrap_or(fallback);
    if matches!(stored, Field::Missing | Field::Assumed(_)) {
        assumptions.push(TrainingAssumption { input, value });
    }
    value
}
pub struct MaterialLookup {
    /// Only phases with an explicit item row are ranked.
    pub matches: Vec<(Id, u32, quests::Yield)>,
    /// Empty or absent samples cannot establish a zero rate.
    pub unknown: Vec<(Id, u32)>,
}
#[derive(Clone, Debug, Serialize)]
pub struct QuestEntry {
    pub quest: Quest,
    pub availability: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct RegionalQuests {
    pub region: Region,
    pub now: i64,
    pub weekday: u32,
    pub reset_offset_seconds: i64,
    pub event: Vec<QuestEntry>,
    pub daily: Vec<QuestEntry>,
    pub free: Vec<QuestEntry>,
}
fn growth(curve: &[u32], level: u32) -> Result<u32> {
    let index = level.checked_sub(1).context("invalid level zero")? as usize;
    curve
        .get(index)
        .copied()
        .context("level outside catalog ATK growth curve")
}
impl Backend {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            store: Store::open(path)?,
        })
    }
    pub fn data(&self, region: Region) -> Result<GameData> {
        let data = self
            .store
            .game(region)?
            .context("regional catalog has not been synced")?;
        ensure!(
            data.region == region,
            "regional catalog mismatch: expected {}, found {}",
            region.code(),
            data.region.code()
        );
        Ok(data)
    }
    pub fn list_quests(&self, region: Region, now: i64) -> Result<RegionalQuests> {
        let game = self.data(region)?;
        let rows = |list: Vec<quests::Listing<'_>>| {
            list.into_iter()
                .map(|entry| QuestEntry {
                    quest: entry.quest.clone(),
                    availability: format!("{:?}", entry.availability),
                })
                .collect()
        };
        Ok(RegionalQuests {
            region,
            now,
            weekday: quests::weekday(region, now),
            reset_offset_seconds: quests::daily_reset_offset_seconds(region),
            event: rows(quests::event_quests(&game, now)),
            daily: rows(quests::daily_quests(&game, now)),
            free: rows(quests::free_quests(&game, now)),
        })
    }
    pub fn status(&self, region: Region) -> Result<CatalogStatus> {
        let data = self.store.game(region)?;
        Ok(match data {
            Some(g) => CatalogStatus {
                region,
                planning_ready: self.store.has_current_projection(region, &g.version)?,
                version: Some(g.version),
                servants: g.servants.len(),
                equips: g.equips.len(),
                wars: g.wars.len(),
            },
            None => CatalogStatus {
                region,
                planning_ready: false,
                version: None,
                servants: 0,
                equips: 0,
                wars: 0,
            },
        })
    }
    pub fn refresh(&mut self, source: &impl PublicSource, region: Region) -> Result<Refresh> {
        fgo_catalog::refresh(&mut self.store, source, region)
    }
    pub fn phase(
        &self,
        source: &impl PublicSource,
        region: Region,
        q: Id,
        phase: u32,
    ) -> Result<QuestSnapshot> {
        fgo_catalog::quest_phase(&self.store, source, region, q, phase)
    }
    pub fn import(
        &self,
        region: Region,
        profile: &str,
        bytes: &[u8],
        user_index: Option<usize>,
    ) -> Result<i64> {
        let snapshot = fgo_importer::import_bytes(bytes, &self.data(region)?, profile, user_index)?;
        self.store.save_player(&snapshot)
    }
    pub fn preset(&self, region: Region, name: &str, input: &ManualBox) -> Result<PlayerSnapshot> {
        let snapshot = manual_box(input, &self.data(region)?, name)?;
        self.store.save_preset(name, &snapshot)?;
        Ok(snapshot)
    }
    pub fn use_preset(&self, region: Region, name: &str, profile: &str) -> Result<i64> {
        let mut snapshot = self
            .store
            .preset(region, name)?
            .context("unknown regional Box preset")?;
        snapshot.profile = profile.to_owned();
        self.store.save_player(&snapshot)
    }
    /// Fetch uncached candidates and use a single regional revision for the ranking.
    pub fn material_lookup(
        &self,
        source: &impl PublicSource,
        region: Region,
        item: Id,
        candidates: &[(Id, u32)],
    ) -> Result<MaterialLookup> {
        let version = self
            .store
            .version(region)?
            .context("regional catalog has not been synced")?;
        let mut phases = BTreeMap::new();
        for &(id, phase) in candidates {
            if let std::collections::btree_map::Entry::Vacant(entry) = phases.entry((id, phase)) {
                let snapshot = self.phase(source, region, id, phase)?;
                ensure!(
                    snapshot.version == version,
                    "catalog changed during material lookup"
                );
                entry.insert(snapshot);
            }
        }
        let unknown = phases
            .iter()
            .filter(|(_, p)| {
                matches!(
                    quests::expected_per_ap(p, item),
                    quests::Yield::UnknownSamples
                )
            })
            .map(|(key, _)| *key)
            .collect();
        let matches = quests::material_quests(region, phases.values(), item)
            .into_iter()
            .map(|(p, y)| (p.quest.id, p.phase, y))
            .collect();
        Ok(MaterialLookup { matches, unknown })
    }
    pub fn preview(
        &self,
        source: &impl PublicSource,
        request: PreviewRequest<'_>,
    ) -> Result<Preview> {
        self.preview_with_appearance(source, request, None)
    }
    /// A selected battle sprite or costume takes precedence over the highest unlocked standard sprite.
    pub fn preview_with_appearance(
        &self,
        source: &impl PublicSource,
        r: PreviewRequest<'_>,
        appearance: Option<Appearance>,
    ) -> Result<Preview> {
        let game = self.data(r.region)?;
        let player = self
            .store
            .player(r.region, r.profile)?
            .context("unknown regional profile")?;
        let copy = player
            .servants
            .get(r.copy)
            .context("unknown servant copy")?;
        let servant = game
            .servants
            .get(&copy.card.id)
            .context("servant missing from regional catalog")?;
        let ascension = copy.card.limit_count.value().copied();
        let mut assumptions = Vec::new();
        let total = if let Some(atk) = r.attack_override {
            Field::UserSpecified(atk)
        } else {
            let level = training(
                TrainingInput::ServantLevel,
                &copy.card.level,
                servant.minimum_level(ascension),
                &mut assumptions,
            );
            let base = growth(&servant.atk_growth, level)?;
            let fou = training(TrainingInput::FouAtk, &copy.fou_atk, 0, &mut assumptions);
            let mut specified = matches!(copy.card.level, Field::UserSpecified(_))
                || matches!(copy.fou_atk, Field::UserSpecified(_));
            let mut value = base.checked_add(fou).context("ATK overflow")?;
            if let Some(key) = r.equip_copy {
                let equipped = player.equips.get(key).context("unknown equipped CE copy")?;
                let equip = game
                    .equips
                    .get(&equipped.id)
                    .context("CE missing from regional catalog")?;
                let level = training(
                    TrainingInput::CraftEssenceLevel,
                    &equipped.level,
                    1,
                    &mut assumptions,
                );
                value = value
                    .checked_add(growth(&equip.atk_growth, level)?)
                    .context("ATK overflow")?;
                specified |= matches!(equipped.level, Field::UserSpecified(_));
            }
            if !assumptions.is_empty() {
                Field::Assumed(value)
            } else if specified {
                Field::UserSpecified(value)
            } else {
                Field::Actual(value)
            }
        };
        let np_level = training(TrainingInput::NpLevel, &copy.np_level, 1, &mut assumptions);
        let q = self.phase(source, r.region, r.quest, r.phase)?;
        ensure!(
            q.version == game.version,
            "catalog changed during preview; retry"
        );
        let attack = Attack {
            servant_id: servant.id,
            np_id: r.np,
            np_level,
            total_attack: *total.value().context("missing ATK")?,
            target: r.target,
            effects: r.effects,
            defenses: r.defenses,
        };
        let wave = fgo_simulator::simulate_np(&game, &q, r.wave, &attack)?;
        let sprite = appearance.unwrap_or_else(|| Appearance::from_progress(ascension));
        let key = Animation {
            servant: servant.id,
            np: r.np,
            appearance: sprite,
        };
        let hits = wave
            .enemies
            .iter()
            .map(|enemy| enemy.hits.len())
            .max()
            .unwrap_or(0);
        let targeting = if r.target.is_some() {
            Targeting::Single
        } else {
            Targeting::All
        };
        let timing = animation_time(
            key,
            hits.try_into()?,
            targeting,
            &self.store.timing_overrides(r.region)?,
        );
        Ok(Preview {
            attack: total,
            np_level: match copy.np_level {
                Field::Missing => Field::Assumed(np_level),
                ref stored => stored.clone(),
            },
            assumptions,
            appearance: match appearance {
                Some(selected) => Field::UserSpecified(selected),
                None => Field::Assumed(sprite),
            },
            timing,
            wave,
        })
    }
}
