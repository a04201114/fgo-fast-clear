use super::*;
use std::collections::BTreeMap;

fn map<'a>(user: &'a Value, name: &str) -> Result<Option<&'a Object>> {
    user.get(name)
        .filter(|v| !v.is_null())
        .map(|v| {
            v.as_object()
                .with_context(|| format!("expected map {name}"))
        })
        .transpose()
}
fn specified(v: Option<&Value>) -> Result<Field<u32>> {
    match v.filter(|v| !v.is_null()) {
        Some(v) => Ok(Field::UserSpecified(small(v)?)),
        None => Ok(Field::Missing),
    }
}
fn positive(v: Option<&Value>) -> Result<Field<u32>> {
    match v.filter(|v| !v.is_null()) {
        Some(v) => {
            let n = small(v)?;
            Ok(if n == 0 {
                Field::Missing
            } else {
                Field::UserSpecified(n)
            })
        }
        None => Ok(Field::Missing),
    }
}
fn slots<const N: usize>(v: Option<&Value>) -> Result<[Field<u32>; N]> {
    let mut out = std::array::from_fn(|_| Field::Missing);
    if let Some(v) = v.filter(|v| !v.is_null()) {
        for (index, n) in v
            .as_array()
            .context("expected skill levels")?
            .iter()
            .take(N)
            .enumerate()
        {
            out[index] = specified(Some(n))?;
        }
    }
    Ok(out)
}
fn fou(plan: &Object) -> Result<Field<u32>> {
    for (key, base, step) in [
        ("fouAtk5", 2000, 100),
        ("fouAtk", 1000, 20),
        ("fouAtk3", 0, 50),
    ] {
        if let Some(v) = plan.get(key).filter(|v| !v.is_null()) {
            let n = small(v)?;
            if n > 0 || key == "fouAtk3" {
                return Ok(Field::UserSpecified(
                    n.checked_mul(step)
                        .and_then(|v| v.checked_add(base))
                        .context("Fou ATK overflow")?,
                ));
            }
        }
    }
    Ok(Field::Missing)
}
pub(super) fn import(
    root: &Value,
    game: &GameData,
    profile: &str,
    which: Option<usize>,
) -> Result<PlayerSnapshot> {
    ensure!(
        small(root.get("version").context("missing Chaldea version")?)? == 4,
        "only Chaldea UserData v4 is supported"
    );
    let users = root["users"].as_array().context("expected users array")?;
    let index = match which {
        Some(i) => i,
        None => root
            .get("curUserKey")
            .filter(|v| !v.is_null())
            .map(number)
            .transpose()?
            .unwrap_or(0)
            .try_into()?,
    };
    let user = users
        .get(index)
        .context("Chaldea user index out of range")?;
    ensure!(user.is_object(), "expected a Chaldea user object");
    let region: Region = user
        .get("region")
        .filter(|v| !v.is_null())
        .map(|v| v.as_str().context("invalid user region"))
        .transpose()?
        .unwrap_or("JP")
        .parse()
        .map_err(anyhow::Error::msg)?;
    ensure!(
        game.region == region,
        "selected Chaldea user belongs to {}, catalog is {}",
        region.code(),
        game.region.code()
    );
    let mut player = PlayerSnapshot::new(region, profile.into(), Origin::ChaldeaV4);
    let servant_nos: BTreeMap<_, _> = game
        .servants
        .values()
        .filter(|s| s.collection_no != 0)
        .map(|s| (s.collection_no, s.id))
        .collect();
    let ce_nos: BTreeMap<_, _> = game
        .equips
        .values()
        .filter(|e| e.collection_no != 0)
        .map(|e| (e.collection_no, e.id))
        .collect();
    let duplicates = map(user, "dupServantMapping")?;
    for (key, status) in map(user, "servants")?.into_iter().flatten() {
        let Some(cur) = map(status, "cur")? else {
            continue;
        };
        if cur
            .get("favorite")
            .filter(|v| !v.is_null())
            .map(|v| v.as_bool().context("invalid favorite"))
            .transpose()?
            != Some(true)
        {
            continue;
        }
        let collection = match duplicates.and_then(|m| m.get(key)) {
            Some(no) => small(no)?,
            None => key.parse()?,
        };
        let Some(&id) = servant_nos.get(&collection) else {
            // Chaldea backups can include newer/JP-only collection numbers not yet in this region's catalog.
            player.unclassified.insert(
                format!("svt-{key}"),
                OwnedCard {
                    id: collection,
                    level: Field::Missing,
                    limit_count: specified(cur.get("ascension"))?,
                    location: Field::Missing,
                },
            );
            continue;
        };
        // v4 SvtPlan records ascension and grails, but does not encode a servant's current level.
        let card = OwnedCard {
            id,
            level: Field::Missing,
            limit_count: specified(cur.get("ascension"))?,
            location: Field::Missing,
        };
        player.servants.insert(
            key.clone(),
            OwnedServant {
                card,
                np_level: positive(cur.get("npLv"))?,
                skills: slots(cur.get("skills"))?,
                appends: slots(cur.get("appendSkills"))?,
                fou_atk: fou(cur)?,
                grails: specified(cur.get("grail"))?,
            },
        );
    }
    for (key, status) in map(user, "craftEssences")?.into_iter().flatten() {
        if status
            .get("status")
            .filter(|v| !v.is_null())
            .map(small)
            .transpose()?
            != Some(2)
        {
            continue;
        }
        let no = key.parse()?;
        let Some(&id) = ce_nos.get(&no) else {
            player.unclassified.insert(
                format!("ce-{key}"),
                OwnedCard {
                    id: no,
                    level: positive(status.get("lv"))?,
                    limit_count: specified(status.get("limitCount"))?,
                    location: Field::Missing,
                },
            );
            continue;
        };
        player.equips.insert(
            key.clone(),
            OwnedCard {
                id,
                level: positive(status.get("lv"))?,
                limit_count: specified(status.get("limitCount"))?,
                location: Field::Missing,
            },
        );
    }
    for (key, v) in map(user, "items")?.into_iter().flatten() {
        if v.is_null() {
            continue;
        }
        player
            .items
            .insert(key.parse()?, Field::UserSpecified(number(v)?));
    }
    for (key, v) in map(user, "mysticCodes")?.into_iter().flatten() {
        let level = positive(Some(v))?;
        if level != Field::Missing {
            player.mystic_codes.insert(key.parse()?, level);
        }
    }
    for s in game.servants.values() {
        if let Some(n) = s.coin.as_ref().and_then(|c| player.items.get(&c.item.id)) {
            player.coins.insert(s.id, n.clone());
        }
    }
    Ok(player)
}
