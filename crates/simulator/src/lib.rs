//! Deterministic single-NP resolution at the game's minimum damage roll.
use anyhow::{bail, ensure, Context, Result};
use fgo_domain::*;
use num_bigint::BigUint;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod battle;
pub use battle::*;

/// Signed additive modifiers in per mille. Flat damage and cut are integer HP.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub attack_up: i32,
    pub card_up: i32,
    pub np_damage_up: i32,
    pub power_up: i32,
    pub np_gain_up: i32,
    /// Additional card modifiers when commandAtk and commandNpAtk differ.
    pub damage_card_up: i32,
    pub refund_card_up: i32,
    pub flat_damage: i32,
    pub trait_power: Option<(i32, i32)>,
    /// Per-target conditional ATK (e.g. Anti-Class append). Combined in the ATK/DEF bracket.
    pub enemy_attack_up: BTreeMap<Id, i32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Defense {
    pub defense_up: i32,
    pub special_defense: i32,
    pub card_resist: i32,
    pub flat_cut: i32,
}
#[derive(Clone, Debug)]
pub struct Attack {
    pub servant_id: Id,
    pub np_id: Id,
    pub np_level: u32,
    pub total_attack: u32,
    pub target: Option<Id>,
    pub effects: Effects,
    pub defenses: BTreeMap<Id, Defense>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub hp_before: u64,
    pub damage: u64,
    pub hp_after: u64,
    pub overkill: bool,
    /// 100 units = 1% of the NP gauge. 10,000 units = a full gauge.
    pub refund: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EnemyResult {
    pub id: Id,
    pub total_damage: u64,
    pub hp_remaining: u64,
    pub hits: Vec<Hit>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WaveResult {
    pub enemies: Vec<EnemyResult>,
    pub refund: u64,
    pub cleared: bool,
}

/// Keep the entire product exact until the game-defined floor. Factors are per mille.
fn product(base: u64, factors: &[u64]) -> Result<u64> {
    let numerator = factors.iter().fold(BigUint::from(base), |n, &f| n * f);
    (numerator / BigUint::from(1000u32).pow(factors.len() as u32))
        .to_u64()
        .context("result exceeds u64")
}
fn scale(sum: i64, minimum: i64) -> u64 {
    (1000 + sum).max(minimum) as u64
}
fn constant(c: &Constants, key: &str) -> Result<u64> {
    Ok((*c
        .values
        .get(key)
        .with_context(|| format!("missing constant {key}"))?)
    .try_into()?)
}
fn relation(
    table: &BTreeMap<String, BTreeMap<String, u32>>,
    source: &str,
    target: &str,
) -> Result<u64> {
    table
        .get(source)
        .and_then(|r| r.get(target))
        .map(|&v| v.into())
        .with_context(|| format!("missing affinity {source} -> {target}"))
}
fn value(f: &NpFunction, level: usize) -> Result<i64> {
    ensure!(
        f.functvals.is_empty() && f.funcquest_tvals.is_empty(),
        "conditional NP function {} is unsupported",
        f.func_type
    );
    let v = f
        .svals
        .get(level)
        .context("NP level missing from function values")?;
    ensure!(
        v.rate.is_some_and(|r| r >= 1000),
        "probabilistic NP function {} is unsupported",
        f.func_type
    );
    v.value.context("missing NP function Value")
}
fn pre_effect(f: &NpFunction, level: usize, effects: &mut Effects) -> Result<()> {
    ensure!(
        matches!(f.func_type.as_str(), "addState" | "addStateShort")
            && f.func_target_type == "self"
            && f.buffs.len() == 1,
        "unsupported pre-damage function {}",
        f.func_type
    );
    let buff = &f.buffs[0];
    ensure!(
        buff.ck_self_indv.is_empty() && buff.ck_op_indv.is_empty(),
        "conditional pre-damage buff is unsupported"
    );
    let dst = match buff.kind.as_str() {
        "upAtk" => &mut effects.attack_up,
        "upNpdamage" => &mut effects.np_damage_up,
        "upDropnp" => &mut effects.np_gain_up,
        _ => bail!("unsupported pre-damage buff {}", buff.kind),
    };
    *dst = dst
        .checked_add(value(f, level)?.try_into()?)
        .context("NP buff overflow")?;
    Ok(())
}
/// A separate defending hit uses tdAttackRate and the defender's npGain.defence.
/// Both directions floor to hundredths of a percent before applying overkill.
pub fn defending_refund(
    rate: u32,
    enemy: &EnemyModifiers,
    np_gain_up: i32,
    defensive_gain_up: i32,
    overkill: bool,
    constants: &Constants,
) -> Result<u64> {
    let server = enemy.td_attack_rate.context("missing enemy tdAttackRate")?;
    let raw = product(
        rate.into(),
        &[
            server.into(),
            scale(np_gain_up.into(), 0),
            scale(defensive_gain_up.into(), 0),
        ],
    )?;
    if overkill {
        product(raw, &[constant(constants, "OVER_KILL_NP_RATE")?])
    } else {
        Ok(raw)
    }
}
/// Upper bound for a single unbuffed NP. Every hit can overkill every target in the best wave.
pub fn refund_ceiling(
    game: &GameData,
    quest: &QuestSnapshot,
    np: &NoblePhantasm,
    level: u32,
) -> Result<u64> {
    let base = *np
        .np_gain
        .np
        .get(level.checked_sub(1).context("zero NP level")? as usize)
        .context("missing NP gain")?;
    let card = game
        .constants
        .cards
        .get(&np.card)
        .and_then(|c| c.get("1"))
        .context("missing card factors")?
        .adjust_td_gauge;
    if base == 0 || card == 0 {
        return Ok(0);
    }
    let overkill = constant(&game.constants, "OVER_KILL_NP_RATE")?.max(1000);
    let mut best = 0;
    for stage in &quest.stages {
        let mut wave = 0u64;
        for enemy in &stage.enemies {
            let server = enemy
                .server_mod
                .as_ref()
                .and_then(|m| m.td_rate)
                .context("missing refund rate")?;
            let ordinary = product(base.into(), &[card.into(), server.into()])?;
            let refund = product(ordinary, &[overkill])?
                .checked_mul(np.np_distribution.len().try_into()?)
                .context("refund bound overflow")?;
            wave = wave
                .checked_add(refund)
                .context("wave refund bound overflow")?;
        }
        best = best.max(wave);
    }
    Ok(best)
}
pub fn simulate_np(
    game: &GameData,
    quest: &QuestSnapshot,
    wave: u32,
    attack: &Attack,
) -> Result<WaveResult> {
    ensure!(
        game.region == quest.region && game.version == quest.version,
        "catalog and quest region/version mismatch"
    );
    let stage = quest
        .stages
        .iter()
        .find(|s| s.wave == wave)
        .context("wave not available")?;
    resolve_np(game, stage, attack, true)
}

fn resolve_np(
    game: &GameData,
    stage: &Stage,
    attack: &Attack,
    include_pre_effects: bool,
) -> Result<WaveResult> {
    ensure!(
        !stage.enemies.is_empty(),
        "enemy roster unavailable for this phase/wave"
    );
    let servant = game
        .servants
        .get(&attack.servant_id)
        .context("unknown servant")?;
    let np = servant
        .noble_phantasms
        .iter()
        .find(|n| n.id == attack.np_id)
        .context("servant does not have this NP")?;
    ensure!(
        (1..=5).contains(&attack.np_level),
        "NP level must be 1 through 5"
    );
    let level = (attack.np_level - 1) as usize;
    let mut effects = attack.effects.clone();
    let (index, damage) = np
        .functions
        .iter()
        .enumerate()
        .find(|(_, f)| f.func_type.starts_with("damageNp"))
        .context("NP has no damage function")?;
    ensure!(
        matches!(damage.func_type.as_str(), "damageNp" | "damageNpPierce"),
        "unsupported damage function {}",
        damage.func_type
    );
    ensure!(
        !np.functions[index + 1..]
            .iter()
            .any(|f| f.func_type.starts_with("damageNp")),
        "multiple NP damage functions are unsupported"
    );
    if include_pre_effects {
        for f in &np.functions[..index] {
            pre_effect(f, level, &mut effects)?;
        }
    }
    let all = match damage.func_target_type.as_str() {
        "enemyAll" => true,
        "enemy" => false,
        other => bail!("unsupported target type {other}"),
    };
    ensure!(
        if all {
            attack.target.is_none()
        } else {
            attack
                .target
                .is_some_and(|id| stage.enemies.iter().any(|e| e.unique_id == id))
        },
        "single-target NPs require one valid enemy ID; AoE NPs target the whole wave"
    );
    let c = &game.constants;
    let card = c
        .cards
        .get(&np.card)
        .and_then(|c| c.get("1"))
        .context("missing first-position NP card factors")?;
    let class_atk = *c
        .class_attack
        .get(&servant.class_name)
        .context("missing class attack rate")?;
    let np_multiplier = u64::try_from(value(damage, level)?)?;
    let np_gain = *np
        .np_gain
        .np
        .get(level)
        .context("missing npGain.np for NP level")?;
    let weights = &np.np_distribution;
    let weight_sum: u64 = weights.iter().map(|&v| u64::from(v)).sum();
    ensure!(weight_sum > 0, "empty or all-zero NP distribution");
    let mut enemies = Vec::new();
    let mut refund = 0u64;
    let mut seen = BTreeSet::new();
    for enemy in &stage.enemies {
        ensure!(seen.insert(enemy.unique_id), "ambiguous enemy identity");
        ensure!(
            enemy.hp > 0 && enemy.deck == "enemy",
            "unsupported reserve or nonliving enemy"
        );
        if !all && attack.target != Some(enemy.unique_id) {
            enemies.push(EnemyResult {
                id: enemy.unique_id,
                total_damage: 0,
                hp_remaining: enemy.hp,
                hits: vec![],
            });
            continue;
        }
        // Explicitly reject mechanics which can change damage, HP, or on-hit resolution.
        ensure!(
            !enemy
                .enemy_script
                .as_object()
                .is_some_and(|o| !o.is_empty()),
            "scripted enemy {} requires a battle engine",
            enemy.unique_id
        );
        ensure!(
            !enemy.class_passive.as_object().is_some_and(|o| o
                .values()
                .any(|v| v.as_array().is_some_and(|a| !a.is_empty()))),
            "enemy {} has unresolved passives",
            enemy.unique_id
        );
        let defense = attack
            .defenses
            .get(&enemy.unique_id)
            .cloned()
            .unwrap_or_default();
        let common_card = i64::from(effects.card_up) - i64::from(defense.card_resist);
        let card_mod = scale(common_card + i64::from(effects.damage_card_up), 0);
        let refund_card = scale(common_card + i64::from(effects.refund_card_up), 0);
        let target_def = if damage.func_type == "damageNpPierce" {
            defense.defense_up.min(0)
        } else {
            defense.defense_up
        };
        let trait_power = effects
            .trait_power
            .filter(|(id, _)| enemy.traits.iter().any(|t| t.id == *id))
            .map_or(0, |(_, power)| power);
        let factors = [
            np_multiplier,
            card.adjust_atk.into(),
            card_mod,
            class_atk.into(),
            relation(
                &c.class_relation,
                &servant.class_name,
                &enemy.svt.class_name,
            )?,
            relation(
                &c.attribute_relation,
                &servant.attribute,
                &enemy.svt.attribute,
            )?,
            constant(c, "ATTACK_RATE_RANDOM_MIN")?,
            constant(c, "ATTACK_RATE")?,
            scale(
                i64::from(effects.attack_up)
                    + i64::from(
                        effects
                            .enemy_attack_up
                            .get(&enemy.unique_id)
                            .copied()
                            .unwrap_or(0),
                    )
                    - i64::from(target_def),
                0,
            ),
            scale(-i64::from(defense.special_defense), 0),
            scale(
                i64::from(effects.np_damage_up)
                    + i64::from(effects.power_up)
                    + i64::from(trait_power),
                1,
            ),
        ];
        let scaled = product(attack.total_attack.into(), &factors)?;
        let total_damage = (i128::from(scaled) + i128::from(effects.flat_damage)
            - i128::from(defense.flat_cut))
        .max(0)
        .try_into()?;
        let raw_refund = if card.adjust_td_gauge == 0 || np_gain == 0 {
            0
        } else {
            let rate = enemy
                .server_mod
                .as_ref()
                .and_then(|m| m.td_rate)
                .context("missing enemy tdRate for attacking refund")?;
            product(
                np_gain.into(),
                &[
                    card.adjust_td_gauge.into(),
                    refund_card,
                    rate.into(),
                    scale(effects.np_gain_up.into(), 0),
                ],
            )?
        };
        let overkill_refund = product(raw_refund, &[constant(c, "OVER_KILL_NP_RATE")?])?;
        let mut hp = enemy.hp;
        let mut remaining = total_damage;
        let mut hits = Vec::with_capacity(weights.len());
        for (i, &weight) in weights.iter().enumerate() {
            let dealt = if i + 1 == weights.len() {
                remaining
            } else {
                (u128::from(total_damage) * u128::from(weight) / u128::from(weight_sum)) as u64
            };
            remaining -= dealt;
            let hp_after = hp.saturating_sub(dealt);
            let overkill = hp_after == 0;
            let gained = if overkill {
                overkill_refund
            } else {
                raw_refund
            };
            hits.push(Hit {
                hp_before: hp,
                damage: dealt,
                hp_after,
                overkill,
                refund: gained,
            });
            refund = refund.checked_add(gained).context("refund overflow")?;
            hp = hp_after;
        }
        enemies.push(EnemyResult {
            id: enemy.unique_id,
            total_damage,
            hp_remaining: hp,
            hits,
        });
    }
    let cleared = enemies.iter().all(|e| e.hp_remaining == 0);
    Ok(WaveResult {
        enemies,
        refund,
        cleared,
    })
}
