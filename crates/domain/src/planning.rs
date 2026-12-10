use super::*;
use std::collections::BTreeSet;

fn recipes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Index<Recipe>, D::Error> {
    BTreeMap::<String, Recipe>::deserialize(d)?
        .into_iter()
        .map(|(k, v)| Ok((k.parse().map_err(serde::de::Error::custom)?, v)))
        .collect()
}

/// Small projection of Atlas master data shared by the planner and the resource calculator.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrainingData {
    pub rarity: Option<u32>,
    pub cost: Option<u32>,
    pub lv_max: Option<u32>,
    pub exp_growth: Vec<u64>,
    #[serde(deserialize_with = "recipes")]
    pub ascension_materials: Index<Recipe>,
    #[serde(deserialize_with = "recipes")]
    pub skill_materials: Index<Recipe>,
    #[serde(deserialize_with = "recipes")]
    pub append_skill_materials: Index<Recipe>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recipe {
    pub qp: u64,
    pub items: Vec<Ingredient>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ingredient {
    pub item: ItemId,
    pub amount: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ItemId {
    pub id: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoinInfo {
    pub item: ItemId,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendSkill {
    pub num: u32,
    pub skill: Skill,
    #[serde(default)]
    pub unlock_materials: Vec<Ingredient>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Skill {
    pub id: Id,
    pub num: u32,
    pub name: String,
    pub cond_limit_count: u32,
    pub cond_quest_id: u32,
    pub cond_lv: u32,
    pub cool_down: Vec<u32>,
    pub functions: Vec<NpFunction>,
    pub script: serde_json::Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MysticCode {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub skills: Vec<Skill>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NpVariant {
    pub svt_id: Id,
    #[serde(default)]
    pub release_conditions: Vec<VariantCondition>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantCondition {
    pub cond_type: String,
    pub cond_num: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Party {
    /// Slots 1..3 are active, 4..6 are the rear. A swap uses relative positions 1..3 for each row.
    pub slots: [Option<Member>; 6],
    pub mystic_code: Option<Id>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub unit: Unit,
    pub np: Id,
    pub appearance: Option<Appearance>,
    /// Explicit, player-confirmed choices for upgraded or form-dependent variants.
    #[serde(default)]
    pub skill_ids: [Option<Id>; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Unit {
    Owned {
        copy: String,
        ce: Option<String>,
    },
    Support {
        servant: Box<OwnedServant>,
        ce: Option<OwnedEquip>,
    },
}
pub struct Loadout<'a> {
    pub servant: &'a OwnedServant,
    pub equip: Option<&'a OwnedEquip>,
    pub support: bool,
}
impl Member {
    pub fn load<'a>(&'a self, player: &'a PlayerSnapshot) -> Option<Loadout<'a>> {
        match &self.unit {
            Unit::Owned { copy, ce } => Some(Loadout {
                servant: player.servants.get(copy)?,
                equip: match ce {
                    Some(k) => Some(player.equips.get(k)?),
                    None => None,
                },
                support: false,
            }),
            Unit::Support { servant, ce } => Some(Loadout {
                servant,
                equip: ce.as_ref(),
                support: true,
            }),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    Ally1,
    Ally2,
    Ally3,
    Left,
    Right,
    Transform,
    Ch2A,
    Ch2B,
    Ch3A,
    Ch3B,
    Ch3C,
}
impl Target {
    pub fn ally(&self) -> Option<u8> {
        match self {
            Self::Ally1 => Some(1),
            Self::Ally2 => Some(2),
            Self::Ally3 => Some(3),
            _ => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Skill {
        seat: u8,
        skill: u8,
        #[serde(default)]
        targets: Vec<Target>,
    },
    Master {
        skill: u8,
        target: Option<Target>,
    },
    Swap {
        front: u8,
        back: u8,
    },
    Spell {
        seat: u8,
    },
    Target {
        enemy: u8,
    },
    Np {
        seat: u8,
    },
    /// FGA n0/n1/n2. A nonzero count needs an explicit face-card damage assumption.
    CardsBefore {
        count: u8,
    },
    /// Ordinary attacks fill the remaining card slots. FGA encodes this with its normal card picker.
    FaceCards {
        count: u8,
    },
    NoOp,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Turn {
    pub wave: u32,
    pub actions: Vec<Action>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Script {
    pub turns: Vec<Turn>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Evidence {
    pub minimum_roll_per_mille: u32,
    pub waves_cleared: usize,
    pub np_hits: usize,
    pub face_cards: u32,
    pub assumptions: BTreeSet<String>,
    pub uncertainties: BTreeSet<String>,
}
impl Evidence {
    pub fn zero_random(&self, wave_count: usize) -> bool {
        wave_count > 0
            && self.waves_cleared == wave_count
            && self.np_hits > 0
            && self.minimum_roll_per_mille == 900
            && self.face_cards == 0
            && self.assumptions.is_empty()
            && self.uncertainties.is_empty()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pacing {
    pub run_ms: u32,
    pub wave_ms: u32,
    pub turn_ms: u32,
    pub skill_ms: u32,
    pub target_ms: u32,
    pub swap_ms: u32,
    pub card_ms: u32,
    pub spell_ms: u32,
}
impl Default for Pacing {
    fn default() -> Self {
        Self {
            run_ms: 10000,
            wave_ms: 1800,
            turn_ms: 2000,
            skill_ms: 2300,
            target_ms: 350,
            swap_ms: 6500,
            card_ms: 2200,
            spell_ms: 3500,
        }
    }
}
