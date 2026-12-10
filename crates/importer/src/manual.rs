use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ManualBox {
    #[serde(default)]
    pub servants: Vec<ManualServant>,
    #[serde(default)]
    pub equips: Vec<ManualEquip>,
    #[serde(default)]
    pub items: Index<u64>,
    #[serde(default)]
    pub coins: Index<u64>,
    #[serde(default)]
    pub mystic_codes: Index<u32>,
    pub all_class_five_star_embers: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManualServant {
    pub copy: String,
    pub id: Id,
    pub level: Option<u32>,
    pub np_level: Option<u32>,
    pub ascension: Option<u32>,
    pub fou_atk: Option<u32>,
    pub grails: Option<u32>,
    #[serde(default)]
    pub skills: Vec<Option<u32>>,
    #[serde(default)]
    pub appends: Vec<Option<u32>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManualEquip {
    pub copy: String,
    pub id: Id,
    pub level: Option<u32>,
    pub limit_count: Option<u32>,
}
fn value(v: Option<u32>, fallback: u32) -> Field<u32> {
    v.map(Field::UserSpecified)
        .unwrap_or(Field::Assumed(fallback))
}
fn levels<const N: usize>(v: &[Option<u32>], fallback: u32) -> Result<[Field<u32>; N]> {
    ensure!(
        v.len() <= N && v.iter().flatten().all(|x| *x <= 10),
        "invalid manual skill levels"
    );
    Ok(std::array::from_fn(|i| {
        value(v.get(i).copied().flatten(), fallback)
    }))
}
pub fn manual_box(input: &ManualBox, game: &GameData, profile: &str) -> Result<PlayerSnapshot> {
    ensure!(
        !profile.trim().is_empty(),
        "a local profile name is required"
    );
    let mut out = PlayerSnapshot::new(game.region, profile.into(), Origin::Manual);
    let mut keys = BTreeSet::new();
    out.items = input
        .items
        .iter()
        .map(|(&k, &v)| (k, Field::UserSpecified(v)))
        .collect();
    out.coins = input
        .coins
        .iter()
        .map(|(&k, &v)| (k, Field::UserSpecified(v)))
        .collect();
    if let Some(n) = input.all_class_five_star_embers {
        out.all_class_five_star_embers = Field::UserSpecified(n);
    }
    for (&id, &lv) in &input.mystic_codes {
        ensure!(
            game.mystic_codes.contains_key(&id) && (1..=10).contains(&lv),
            "invalid manual Mystic Code"
        );
        out.mystic_codes.insert(id, Field::UserSpecified(lv));
    }
    for s in &input.servants {
        ensure!(
            !s.copy.trim().is_empty() && keys.insert(&s.copy),
            "duplicate or empty manual copy ID"
        );
        let servant = game
            .servants
            .get(&s.id)
            .with_context(|| format!("unknown manual servant {}", s.id))?;
        ensure!(
            s.np_level.is_none_or(|n| (1..=5).contains(&n)),
            "invalid manual NP level"
        );
        let card = OwnedCard {
            id: s.id,
            level: value(s.level, servant.minimum_level(s.ascension)),
            limit_count: value(s.ascension, 0),
            location: Field::Assumed(Location::Inventory),
        };
        out.servants.insert(
            s.copy.clone(),
            OwnedServant {
                card,
                np_level: value(s.np_level, 1),
                skills: levels(&s.skills, 1)?,
                appends: levels(&s.appends, 0)?,
                fou_atk: value(s.fou_atk, 0),
                grails: value(s.grails, 0),
            },
        );
    }
    for e in &input.equips {
        ensure!(
            !e.copy.trim().is_empty() && keys.insert(&e.copy),
            "duplicate or empty manual copy ID"
        );
        ensure!(
            game.equips.contains_key(&e.id),
            "unknown manual CE {}",
            e.id
        );
        out.equips.insert(
            e.copy.clone(),
            OwnedCard {
                id: e.id,
                level: value(e.level, 1),
                limit_count: value(e.limit_count, 0),
                location: Field::Assumed(Location::Inventory),
            },
        );
    }
    Ok(out)
}
