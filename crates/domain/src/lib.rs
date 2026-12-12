//! Shared data types. Rates have explicit units at their point of use.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod timing;
pub use timing::*;
mod planning;
pub use planning::*;

pub type Id = u32;
pub type Index<T> = BTreeMap<Id, T>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Region {
    JP,
    NA,
    TW,
    CN,
    KR,
}
impl Region {
    pub const ALL: [Self; 5] = [Self::JP, Self::NA, Self::TW, Self::CN, Self::KR];
    pub fn code(self) -> &'static str {
        match self {
            Self::JP => "JP",
            Self::NA => "NA",
            Self::TW => "TW",
            Self::CN => "CN",
            Self::KR => "KR",
        }
    }
}
impl std::str::FromStr for Region {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|r| r.code().eq_ignore_ascii_case(text))
            .ok_or("unknown region")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "origin", content = "value", rename_all = "snake_case")]
pub enum Field<T> {
    #[default]
    Missing,
    Assumed(T),
    UserSpecified(T),
    Actual(T),
}
impl<T> Field<T> {
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Missing => None,
            Self::Assumed(v) | Self::UserSpecified(v) | Self::Actual(v) => Some(v),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub hash: String,
    pub timestamp: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameData {
    pub region: Region,
    pub version: Version,
    pub servants: Index<Servant>,
    pub equips: Index<Equip>,
    pub mystic_codes: Index<MysticCode>,
    pub events: Index<Event>,
    pub wars: Index<War>,
    pub items: Index<Named>,
    pub traits: Index<String>,
    pub constants: Constants,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Named {
    pub id: Id,
    pub name: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PortraitAssets {
    #[serde(default)]
    pub faces: PortraitFaces,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PortraitFaces {
    #[serde(default)]
    pub ascension: BTreeMap<String, String>,
    #[serde(default)]
    pub equip: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Servant {
    pub id: Id,
    #[serde(default)]
    pub extra_assets: PortraitAssets,
    pub collection_no: Id,
    pub name: String,
    pub class_name: String,
    pub attribute: String,
    pub atk_growth: Vec<u32>,
    #[serde(default, flatten)]
    pub training: TrainingData,
    #[serde(default)]
    pub skills: Vec<Skill>,
    #[serde(default)]
    pub class_passive: Vec<Skill>,
    #[serde(default)]
    pub append_passive: Vec<AppendSkill>,
    pub coin: Option<CoinInfo>,
    #[serde(default)]
    pub limits: Vec<AscensionLimit>,
    pub noble_phantasms: Vec<NoblePhantasm>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AscensionLimit {
    pub limit_count: u32,
    pub lv_max: u32,
}
impl Servant {
    /// Ascending requires reaching the preceding standard form's level cap.
    pub fn minimum_level(&self, ascension: Option<u32>) -> u32 {
        match ascension {
            Some(count @ 1..=4) => self
                .limits
                .iter()
                .find(|limit| limit.limit_count == count - 1)
                .map_or(1, |limit| limit.lv_max),
            _ => 1,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Equip {
    pub id: Id,
    #[serde(default)]
    pub extra_assets: PortraitAssets,
    pub collection_no: Id,
    pub name: String,
    pub atk_growth: Vec<u32>,
    #[serde(default)]
    pub cost: Option<u32>,
    #[serde(default)]
    pub skills: Vec<Skill>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoblePhantasm {
    pub id: Id,
    pub card: String,
    pub np_distribution: Vec<u32>,
    pub np_gain: NpGain,
    pub functions: Vec<NpFunction>,
    #[serde(default)]
    pub num: Option<u32>,
    #[serde(default)]
    pub cond_quest_id: u32,
    #[serde(default)]
    pub np_svts: Vec<NpVariant>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NpGain {
    pub np: Vec<u32>,
    #[serde(default)]
    pub defence: Vec<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NpFunction {
    pub func_type: String,
    pub func_target_type: String,
    #[serde(default)]
    pub svals: Vec<FunctionValue>,
    #[serde(default)]
    pub follower_vals: Vec<FunctionValue>,
    #[serde(default)]
    pub buffs: Vec<NpBuff>,
    #[serde(default)]
    pub functvals: Vec<Trait>,
    #[serde(default)]
    pub funcquest_tvals: Vec<Trait>,
    #[serde(default)]
    pub script: serde_json::Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NpBuff {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub ck_self_indv: Vec<Trait>,
    #[serde(default)]
    pub ck_op_indv: Vec<Trait>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FunctionValue {
    #[serde(rename = "Value")]
    pub value: Option<i64>,
    #[serde(rename = "Rate")]
    pub rate: Option<i64>,
    #[serde(rename = "Turn")]
    pub turns: Option<i32>,
    #[serde(rename = "Count")]
    pub count: Option<i32>,
    #[serde(rename = "ActSelectIndex")]
    pub select: Option<u8>,
    #[serde(rename = "ActSet")]
    pub act_set: Option<u32>,
    #[serde(rename = "SetLimitCount")]
    pub form: Option<u32>,
    #[serde(rename = "EventId")]
    pub event_id: Option<u32>,
    #[serde(rename = "AddCount")]
    pub add_count: Option<u32>,
    #[serde(rename = "AddRate")]
    pub add_rate: Option<u32>,
    #[serde(rename = "RateCount")]
    pub rate_count: Option<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Constants {
    pub class_relation: BTreeMap<String, BTreeMap<String, u32>>,
    pub class_attack: BTreeMap<String, u32>,
    pub attribute_relation: BTreeMap<String, BTreeMap<String, u32>>,
    pub cards: BTreeMap<String, BTreeMap<String, CardFactors>>,
    pub grail_cost: BTreeMap<String, BTreeMap<String, GrailCost>>,
    pub values: BTreeMap<String, i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardFactors {
    pub adjust_atk: u32,
    pub adjust_td_gauge: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrailCost {
    pub qp: u64,
    pub add_lv_max: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: Id,
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    pub started_at: i64,
    pub ended_at: i64,
    pub war_ids: Vec<Id>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct War {
    pub id: Id,
    pub name: String,
    pub event_id: Id,
    #[serde(default)]
    pub flags: Vec<String>,
    pub spots: Vec<Spot>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spot {
    pub id: Id,
    pub quests: Vec<Quest>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    pub id: Id,
    #[serde(default)]
    pub recommend_lv: String,
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    pub war_id: Id,
    #[serde(default)]
    pub after_clear: String,
    pub consume_type: String,
    pub consume: u32,
    pub opened_at: i64,
    pub closed_at: i64,
    pub phases: Vec<u32>,
    pub release_conditions: Vec<Release>,
    #[serde(default)]
    pub release_overwrites: Vec<ReleaseOverwrite>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseOverwrite {
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub cond_type: Option<String>,
    #[serde(default)]
    pub cond_id: Option<i64>,
    #[serde(default)]
    pub cond_num: Option<i64>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    #[serde(rename = "type")]
    pub kind: String,
    pub target_id: i64,
    pub value: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuestSnapshot {
    pub region: Region,
    pub version: Version,
    pub quest: Quest,
    pub phase: u32,
    pub enemy_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_source_region: Option<Region>,
    pub stages: Vec<Stage>,
    pub drops: Vec<DropSample>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stage {
    pub wave: u32,
    pub enemies: Vec<Enemy>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Enemy {
    pub unique_id: Id,
    pub name: String,
    pub hp: u64,
    pub atk: Option<u64>,
    pub adjust_atk: Option<i64>,
    pub adjust_hp: Option<i64>,
    pub role_type: Option<String>,
    pub svt: EnemyServant,
    pub server_mod: Option<EnemyModifiers>,
    #[serde(default)]
    pub traits: Vec<Trait>,
    #[serde(default)]
    pub deck: String,
    #[serde(default)]
    pub enemy_script: serde_json::Value,
    #[serde(default)]
    pub class_passive: serde_json::Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trait {
    pub id: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnemyServant {
    pub id: Id,
    pub class_name: String,
    pub attribute: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnemyModifiers {
    pub td_rate: Option<u32>,
    pub td_attack_rate: Option<u32>,
    pub star_rate: Option<i32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropSample {
    #[serde(rename = "type")]
    pub kind: String,
    pub object_id: Id,
    pub num: u64,
    pub drop_count: u64,
    pub runs: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Origin {
    Portable,
    Toplogin,
    ChaldeaV4,
    Manual,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Location {
    Inventory,
    Storage,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerSnapshot {
    pub region: Region,
    pub profile: String,
    pub origin: Origin,
    pub servants: BTreeMap<String, OwnedServant>,
    pub equips: BTreeMap<String, OwnedEquip>,
    /// Master IDs absent from both regional indices (e.g. experience cards or newer data).
    pub unclassified: BTreeMap<String, OwnedCard>,
    pub items: Index<Field<u64>>,
    pub mystic_codes: Index<Field<u32>>,
    #[serde(default)]
    pub servant_exp: BTreeMap<String, Field<u64>>,
    #[serde(default)]
    pub coins: Index<Field<u64>>,
    #[serde(default)]
    pub all_class_five_star_embers: Field<u64>,
}
impl PlayerSnapshot {
    pub fn new(region: Region, profile: String, origin: Origin) -> Self {
        Self {
            region,
            profile,
            origin,
            servants: Default::default(),
            equips: Default::default(),
            unclassified: Default::default(),
            items: Default::default(),
            mystic_codes: Default::default(),
            servant_exp: Default::default(),
            coins: Default::default(),
            all_class_five_star_embers: Field::Missing,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnedCard {
    pub id: Id,
    pub level: Field<u32>,
    pub limit_count: Field<u32>,
    pub location: Field<Location>,
}
pub type OwnedEquip = OwnedCard;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnedServant {
    pub card: OwnedCard,
    pub np_level: Field<u32>,
    pub skills: [Field<u32>; 3],
    /// Index zero is append skill number 100. The fifth slot is 104.
    pub appends: [Field<u32>; 5],
    pub fou_atk: Field<u32>,
    pub grails: Field<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SolveRequest {
    pub region: Region,
    pub profile: String,
    pub quest_id: Id,
    pub phase: u32,
    pub max_turns: Field<u32>,
    pub allowed_servant_copies: Option<Vec<String>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattlePlan {
    pub request: SolveRequest,
    pub data_version: Version,
    pub turns: Vec<PlanTurn>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanTurn {
    pub wave: u32,
    pub servant_copy: String,
    pub np_id: Id,
    pub target: Option<Id>,
}
