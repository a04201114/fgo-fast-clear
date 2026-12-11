//! Project a user-selected export onto the minimal calibration/Box schema before persistence.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Portable,
    Toplogin,
    Chaldea,
    Manual,
}
const TABLES: &[(&str, &[&str])] = &[
    (
        "userSvt",
        &[
            "id",
            "svtId",
            "lv",
            "exp",
            "limitCount",
            "adjustAtk",
            "treasureDeviceLv1",
            "skillLv1",
            "skillLv2",
            "skillLv3",
            "exceedCount",
            "updatedAt",
        ],
    ),
    (
        "userSvtStorage",
        &[
            "id",
            "svtId",
            "lv",
            "exp",
            "limitCount",
            "adjustAtk",
            "treasureDeviceLv1",
            "skillLv1",
            "skillLv2",
            "skillLv3",
            "exceedCount",
            "updatedAt",
        ],
    ),
    ("userItem", &["itemId", "num"]),
    ("userEquip", &["id", "equipId", "lv"]),
    ("userGame", &["qp", "rkchannel"]),
    ("userSvtCoin", &["svtId", "num"]),
    ("userSvtAppendPassiveSkill", &["svtId", "unlockNums"]),
    (
        "userSvtAppendPassiveSkillLv",
        &[
            "userSvtId",
            "appendPassiveSkillNums",
            "appendPassiveSkillLvs",
        ],
    ),
];
fn project(
    bytes: &[u8],
    format: Format,
    game: &GameData,
    profile: &str,
    user: Option<usize>,
) -> Result<PlayerSnapshot> {
    ensure!(!profile.trim().is_empty(), "local profile name required");
    let root = decode(bytes, game.region)?;
    if let Some(region) = root.get("region") {
        ensure!(
            region.as_str() == Some(game.region.code()),
            "selected server disagrees with file"
        );
    }
    let snapshot = match format {
        Format::Portable => {
            ensure!(user.is_none(), "unexpected account index");
            portable::import(root, game.region, profile)
        }
        Format::Manual => {
            ensure!(
                user.is_none() && (root.get("servants").is_some() || root.get("equips").is_some()),
                "expected manual Box"
            );
            manual_box(&serde_json::from_value(root)?, game, profile)
        }
        Format::Chaldea => chaldea::import(&root, game, profile, user),
        Format::Toplogin => {
            ensure!(user.is_none(), "toplogin has a single selected Box");
            if let Some(response) = root.get("response") {
                ensure!(
                    response.as_array().is_some_and(|rs| rs.iter().any(|r| r
                        .get("nid")
                        .and_then(Value::as_str)
                        == Some("toplogin")
                        && r.get("resCode").and_then(Value::as_str) == Some("00"))),
                    "no successful toplogin record"
                );
            }
            let cache = root
                .get("cache")
                .and_then(Value::as_object)
                .context("missing toplogin cache")?;
            let mut clean = Object::new();
            for name in ["replaced", "updated"] {
                let Some(raw) = cache.get(name) else { continue };
                let source = raw.as_object().context("invalid cache section")?;
                let mut out = Object::new();
                if source.contains_key("globalUser") {
                    ensure!(
                        game.region == Region::NA,
                        "NA marker disagrees with selected server"
                    );
                }
                for &(table, keys) in TABLES {
                    let Some(raw) = source.get(table) else {
                        continue;
                    };
                    let mut rows = Vec::new();
                    for row in raw.as_array().context("invalid table")? {
                        let row = row.as_object().context("invalid row")?;
                        let projected: Object = keys
                            .iter()
                            .filter_map(|&k| row.get(k).map(|v| (k.into(), v.clone())))
                            .collect();
                        rows.push(Value::Object(projected));
                    }
                    out.insert(table.into(), Value::Array(rows));
                }
                clean.insert(name.into(), Value::Object(out));
            }
            top::import(&serde_json::json!({"cache":clean}), game, profile)
        }
    }?;
    for s in snapshot.servants.values() {
        let master = game.servants.get(&s.card.id).context("unknown servant")?;
        ensure!(
            s.card
                .level
                .value()
                .is_none_or(|n| *n > 0 && (*n as usize) <= master.atk_growth.len())
                && s.card.limit_count.value().is_none_or(|n| *n <= 4),
            "invalid servant level or ascension"
        );
        ensure!(
            s.np_level.value().is_none_or(|n| (1..=5).contains(n))
                && s.skills
                    .iter()
                    .chain(&s.appends)
                    .all(|v| v.value().is_none_or(|n| *n <= 10)),
            "invalid NP or skill level"
        );
    }
    for c in snapshot.equips.values() {
        let ce = game.equips.get(&c.id).context("unknown CE")?;
        ensure!(
            c.level
                .value()
                .is_none_or(|n| *n > 0 && (*n as usize) <= ce.atk_growth.len())
                && c.limit_count.value().is_none_or(|n| *n <= 4),
            "invalid CE level or limit"
        );
    }
    ensure!(
        snapshot
            .mystic_codes
            .values()
            .all(|v| v.value().is_none_or(|n| (1..=10).contains(n))),
        "invalid Mystic Code level"
    );
    ensure!(
        !snapshot.servants.is_empty()
            || !snapshot.equips.is_empty()
            || !snapshot.items.is_empty()
            || !snapshot.mystic_codes.is_empty(),
        "empty Box"
    );
    ensure!(
        snapshot
            .servants
            .values()
            .all(|s| s.fou_atk.value().is_none_or(|n| *n <= 2000)
                && s.grails.value().is_none_or(|n| *n <= 120)),
        "invalid training"
    );
    Ok(if matches!(format, Format::Portable) {
        snapshot
    } else {
        portable::anonymize(snapshot)
    })
}

pub fn selected(
    bytes: &[u8],
    format: Format,
    game: &GameData,
    profile: &str,
    user: Option<usize>,
) -> Result<PlayerSnapshot> {
    project(bytes, format, game, profile, user)
        .map_err(|_| anyhow!("invalid Box, region or catalog"))
}
