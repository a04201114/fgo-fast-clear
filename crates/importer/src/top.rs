use super::*;
use std::collections::BTreeMap;

fn rows<'a>(section: Option<&'a Object>, table: &str) -> Result<&'a [Value]> {
    match section.and_then(|s| s.get(table)) {
        Some(v) => v
            .as_array()
            .map(Vec::as_slice)
            .with_context(|| format!("{table} must be an array")),
        None => Ok(&[]),
    }
}
fn record(v: &Value) -> Result<&Object> {
    v.as_object().context("expected a cache table record")
}

#[derive(Default)]
struct AppendLevels {
    slots: Option<Vec<u32>>,
    levels: Option<Vec<u32>>,
    known: BTreeMap<u32, u32>,
}
impl AppendLevels {
    fn patch(&mut self, row: &Object) -> Result<()> {
        if let Some(v) = row.get("appendPassiveSkillNums") {
            self.slots = Some(numbers(v)?);
        }
        if let Some(v) = row.get("appendPassiveSkillLvs") {
            self.levels = Some(numbers(v)?);
        }
        if let (Some(slots), Some(lvs)) = (&self.slots, &self.levels) {
            if slots.len() != lvs.len() {
                ensure!(
                    !(row.contains_key("appendPassiveSkillNums")
                        && row.contains_key("appendPassiveSkillLvs")),
                    "append slot/level array lengths differ"
                );
                return Ok(()); // The complementary half can arrive in a later patch.
            }
            if slots.is_empty() {
                self.known.clear()
            }
            for (&slot, &lv) in slots.iter().zip(lvs) {
                if (100..=104).contains(&slot) {
                    ensure!(lv <= 10, "invalid append level");
                    self.known.insert(slot, lv);
                }
            }
        }
        Ok(())
    }
}

pub(super) fn import(root: &Value, game: &GameData, profile: &str) -> Result<PlayerSnapshot> {
    let cache = root
        .get("cache")
        .and_then(Value::as_object)
        .context("expected toplogin cache")?;
    let mut player = PlayerSnapshot::new(game.region, profile.into(), Origin::Toplogin);
    let section = |name| {
        cache
            .get(name)
            .map(|v| {
                v.as_object()
                    .with_context(|| format!("invalid cache.{name}"))
            })
            .transpose()
    };
    let replaced = section("replaced")?;
    let updated = section("updated")?;
    // These are the upstream model's distinctive markers. Other payloads need the caller's region.
    if let Some(section) = replaced {
        let user = rows(Some(section), "userGame")?.first();
        let identified = if section.contains_key("globalUser") {
            Some(Region::NA)
        } else if user
            .and_then(|u| u.get("rkchannel"))
            .and_then(|v| number(v).ok())
            == Some(1000)
        {
            Some(Region::TW)
        } else if user.and_then(|u| u.get("friendCode")).is_some_and(|v| {
            v.as_str().map_or_else(
                || v.as_u64().is_some_and(|n| n >= 100_000_000_000),
                |s| s.len() >= 12,
            )
        }) {
            Some(Region::CN)
        } else {
            None
        };
        ensure!(
            identified.is_none_or(|r| r == game.region),
            "toplogin region marker disagrees with selected catalog"
        );
    }
    ensure!(
        [replaced, updated].into_iter().flatten().any(|s| [
            "userSvt",
            "userSvtStorage",
            "userItem",
            "userEquip"
        ]
        .iter()
        .any(|t| s.contains_key(*t))),
        "no recognized Box tables"
    );
    let mut cards: BTreeMap<u64, (Location, Object)> = BTreeMap::new();
    let mut unlocks: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
    let mut levels: BTreeMap<u64, AppendLevels> = BTreeMap::new();
    let mut mystic: BTreeMap<u64, Object> = BTreeMap::new();
    // Updated rows can be field patches. Move a copy between inventory and second archive by ID.
    for section in [replaced, updated] {
        for v in rows(section, "userGame")? {
            if let Some(qp) = record(v)?.get("qp") {
                player.items.insert(1, Field::Actual(number(qp)?));
            }
        }
        for v in rows(section, "userSvtCoin")? {
            let row = record(v)?;
            if let Some(n) = row.get("num") {
                player.coins.insert(
                    required(row, "svtId")?.try_into()?,
                    Field::Actual(number(n)?),
                );
            }
        }
        for (table, loc) in [
            ("userSvt", Location::Inventory),
            ("userSvtStorage", Location::Storage),
        ] {
            for v in rows(section, table)? {
                let row = record(v)?;
                let copy = required(row, "id")?;
                let (location, old) = cards
                    .entry(copy)
                    .or_insert_with(|| (loc.clone(), Object::new()));
                if let (Some(a), Some(b)) = (old.get("svtId"), row.get("svtId")) {
                    ensure!(
                        number(a)? == number(b)?,
                        "copy {copy} has conflicting master IDs"
                    );
                }
                let old_stamp = old.get("updatedAt").map(number).transpose()?;
                let new_stamp = row.get("updatedAt").map(number).transpose()?;
                if matches!((old_stamp,new_stamp),(Some(a),Some(b)) if b<a) {
                    for (key, value) in row {
                        old.entry(key).or_insert_with(|| value.clone());
                    }
                } else {
                    old.extend(row.clone());
                    *location = loc.clone();
                }
            }
        }
        for v in rows(section, "userSvtAppendPassiveSkill")? {
            let row = record(v)?;
            if let Some(slots) = row.get("unlockNums") {
                unlocks.insert(required(row, "svtId")?, numbers(slots)?);
            }
        }
        for v in rows(section, "userSvtAppendPassiveSkillLv")? {
            let row = record(v)?;
            levels
                .entry(required(row, "userSvtId")?)
                .or_default()
                .patch(row)?;
        }
        for v in rows(section, "userItem")? {
            let row = record(v)?;
            let id = required(row, "itemId")?.try_into()?;
            let count = player.items.entry(id).or_default();
            if let Some(n) = row.get("num") {
                *count = Field::Actual(number(n)?);
            }
        }
        for v in rows(section, "userEquip")? {
            let row = record(v)?;
            mystic
                .entry(required(row, "id")?)
                .or_default()
                .extend(row.clone());
        }
    }
    for row in mystic.values() {
        player
            .mystic_codes
            .insert(required(row, "equipId")?.try_into()?, field(row, "lv")?);
    }
    let all_unlocks = replaced.is_some_and(|s| s.contains_key("userSvtAppendPassiveSkill"));
    for (copy, (loc, row)) in cards {
        let id: Id = required(&row, "svtId")
            .with_context(|| format!("incomplete copy {copy}"))?
            .try_into()?;
        let card = OwnedCard {
            id,
            level: field(&row, "lv")?,
            limit_count: field(&row, "limitCount")?,
            location: Field::Actual(loc),
        };
        let key = copy.to_string();
        if game.equips.contains_key(&id) {
            player.equips.insert(key, card);
            continue;
        }
        if !game.servants.contains_key(&id) {
            player.unclassified.insert(key, card);
            continue;
        }
        let unlock = unlocks.get(&u64::from(id));
        if let Some(exp) = row.get("exp") {
            player
                .servant_exp
                .insert(key.clone(), Field::Actual(number(exp)?));
        }
        let per_copy = levels.get(&copy);
        if let Some(p) = per_copy {
            ensure!(
                p.slots.as_ref().map(Vec::len) == p.levels.as_ref().map(Vec::len),
                "incomplete append arrays for copy {copy}"
            )
        }
        let appends = std::array::from_fn(|i| {
            let slot = 100 + i as u32;
            if let Some(&lv) = per_copy.and_then(|p| p.known.get(&slot)) {
                return Field::Actual(lv);
            }
            if let Some(slots) = unlock {
                return Field::Actual(u32::from(slots.contains(&slot)));
            }
            if all_unlocks {
                Field::Actual(0)
            } else {
                Field::Missing
            }
        });
        let fou_atk = match field(&row, "adjustAtk")? {
            Field::Actual(v) => Field::Actual(v.checked_mul(10).context("Fou ATK overflow")?),
            v => v,
        };
        player.servants.insert(
            key,
            OwnedServant {
                card,
                appends,
                skills: [
                    field(&row, "skillLv1")?,
                    field(&row, "skillLv2")?,
                    field(&row, "skillLv3")?,
                ],
                fou_atk,
                np_level: field(&row, "treasureDeviceLv1")?,
                grails: field(&row, "exceedCount")?,
            },
        );
    }
    if replaced.is_some_and(|s| s.contains_key("userSvt") && s.contains_key("userSvtStorage")) {
        player.all_class_five_star_embers = Field::Actual(
            player
                .unclassified
                .values()
                .filter(|c| c.id == 9_770_500)
                .count()
                .try_into()?,
        );
    }
    Ok(player)
}
