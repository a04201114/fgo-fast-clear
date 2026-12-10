use anyhow::{ensure, Context, Result};
use fgo_domain::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Guaranteed,
    FaceCards,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// 0 through 6. With no ID list, the region's eventDropUp effects select event CEs.
    pub event_slots: u8,
    pub event_id: Option<Id>,
    pub event_ces: BTreeSet<Id>,
    pub bond_per_mille: u32,
    pub bond_flat: u32,
    pub qp_per_mille: u32,
    /// Keys are the relative back-row slots 1..3, values are owned copy IDs.
    pub rear: std::collections::BTreeMap<u8, String>,
    pub max_cost: Option<u32>,
    pub support_servant: Option<Id>,
    pub support_ce: Option<Id>,
    pub support_mlb: bool,
    pub ban_swap: bool,
    pub command_spells: u8,
    pub mode: Mode,
    /// Estimated ordinary card damage against one targeted enemy. A nonzero hit is always conditional.
    pub face_damage: u32,
    /// With no measured card distribution, only certified zero-random clears have a known upper bound.
    pub max_failure_percent: Option<u8>,
}
impl Rules {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.event_slots <= 6
                && self.max_failure_percent.is_none_or(|p| p <= 100)
                && self.command_spells <= 3
                && self.rear.keys().all(|n| (1..=3).contains(n)),
            "invalid constraint range"
        );
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bonuses {
    pub event_slots: u8,
    pub event_drop: u32,
    pub bond_per_mille: u32,
    pub bond_flat: u32,
    pub qp_per_mille: u32,
    pub cost: Option<u32>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub bonuses: Bonuses,
    pub violations: Vec<String>,
}
pub fn equip_skills(e: &Equip, limit: u32) -> impl Iterator<Item = &Skill> {
    // Atlas stores a separate variant at MLB. Distinct skill slots can coexist.
    let mut slots = std::collections::BTreeMap::<u32, &Skill>::new();
    for s in &e.skills {
        if s.cond_limit_count <= limit
            && slots
                .get(&s.num)
                .is_none_or(|old| old.cond_limit_count < s.cond_limit_count)
        {
            slots.insert(s.num, s);
        }
    }
    slots.into_values()
}
pub fn check(g: &GameData, p: &PlayerSnapshot, party: &Party, r: &Rules) -> Result<Check> {
    ensure!(g.region == p.region, "Box/catalog region mismatch");
    r.validate()?;
    let mut b = Bonuses {
        cost: Some(0),
        ..Default::default()
    };
    let mut v = Vec::new();
    let mut copies = BTreeSet::new();
    let mut equips = BTreeSet::new();
    let mut owned_ids = BTreeSet::new();
    let mut supports = 0;
    for (i, slot) in party.slots.iter().enumerate() {
        let Some(m) = slot else { continue };
        let l = m.load(p).context("unknown owned copy or CE")?;
        let s = g
            .servants
            .get(&l.servant.card.id)
            .context("unknown regional servant")?;
        if !s.noble_phantasms.iter().any(|n| n.id == m.np) {
            v.push(format!("invalid NP at slot {}", i + 1))
        }
        if let Unit::Owned { copy, ce } = &m.unit {
            if !copies.insert(copy) || !owned_ids.insert(s.id) {
                v.push("duplicate owned servant".into());
            }
            if ce.as_ref().is_some_and(|c| !equips.insert(c)) {
                v.push("CE copy equipped twice".into());
            }
            b.cost = b
                .cost
                .zip(s.training.cost)
                .and_then(|(a, b)| a.checked_add(b));
        } else {
            supports += 1;
            if r.support_servant.is_some_and(|id| id != s.id)
                || r.support_ce
                    .is_some_and(|id| l.equip.is_none_or(|e| e.id != id))
                || r.support_mlb && l.equip.is_none_or(|e| e.limit_count.value() != Some(&4))
            {
                v.push("support requirement".into());
            }
        }
        if let Some(c) = l.equip {
            let e = g.equips.get(&c.id).context("unknown regional CE")?;
            if !l.support {
                b.cost = b.cost.zip(e.cost).and_then(|(a, b)| a.checked_add(b));
            }
            let mut event = r.event_ces.contains(&e.id);
            for f in equip_skills(e, c.limit_count.value().copied().unwrap_or(0))
                .flat_map(|s| &s.functions)
            {
                let Some(x) = (if l.support {
                    f.follower_vals.first()
                } else {
                    None
                })
                .or_else(|| f.svals.first()) else {
                    continue;
                };
                match f.func_type.as_str() {
                    "eventDropUp" if r.event_id.is_some() && r.event_id == x.event_id => {
                        event = true;
                        b.event_drop = b.event_drop.saturating_add(x.add_count.unwrap_or(0));
                    }
                    "servantFriendshipUp" => {
                        b.bond_flat = b.bond_flat.saturating_add(x.add_count.unwrap_or(0));
                        b.bond_per_mille = b
                            .bond_per_mille
                            .saturating_add(x.rate_count.or(x.add_rate).unwrap_or(0));
                    }
                    "qpDropUp" | "qpDropRateUp" => {
                        b.qp_per_mille = b
                            .qp_per_mille
                            .saturating_add(x.add_rate.or(x.rate_count).unwrap_or(0))
                    }
                    _ => {}
                }
            }
            b.event_slots += u8::from(event);
        }
    }
    if party.slots[0].is_none() {
        v.push("front slot 1 is empty".into());
    }
    if party.slots[..3]
        .windows(2)
        .any(|pair| pair[0].is_none() && pair[1].is_some())
        || party.slots[3..].iter().any(Option::is_some)
            && party.slots[..3].iter().any(Option::is_none)
    {
        v.push("fill front positions before deploying the reserve".into());
    }
    if supports > 1
        || supports == 0 && (r.support_servant.is_some() || r.support_ce.is_some() || r.support_mlb)
    {
        v.push("support count".into());
    }
    for (back, copy) in &r.rear {
        if !matches!(&party.slots[*back as usize+2],Some(Member{unit:Unit::Owned{copy:key,..},..}) if key==copy)
        {
            v.push(format!("rear slot {back} requires {copy}"));
        }
    }
    if r.max_cost
        .is_some_and(|max| b.cost.is_none_or(|cost| cost > max))
    {
        v.push("master Cost exceeded or unknown".into());
    }
    if b.event_slots < r.event_slots {
        v.push("event CE slots".into());
    }
    if b.bond_per_mille < r.bond_per_mille || b.bond_flat < r.bond_flat {
        v.push("bond bonus".into());
    }
    if b.qp_per_mille < r.qp_per_mille {
        v.push("QP bonus".into());
    }
    Ok(Check {
        bonuses: b,
        violations: v,
    })
}
pub fn allows(r: &Rules, script: &Script) -> bool {
    let actions = script.turns.iter().flat_map(|t| &t.actions);
    actions
        .clone()
        .filter(|a| matches!(a, Action::Spell { .. }))
        .count()
        <= usize::from(r.command_spells)
        && !actions
            .clone()
            .any(|a| r.ban_swap && matches!(a, Action::Swap { .. }))
        && !actions.clone().any(|a| {
            r.mode == Mode::Guaranteed
                && matches!(
                    a,
                    Action::FaceCards { .. } | Action::CardsBefore { count: 1.. }
                )
        })
}
