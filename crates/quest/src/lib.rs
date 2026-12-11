//! Calendar queries and phase-level empirical drop rates.
use fgo_domain::*;
use num_bigint::BigUint;
use num_traits::{One, Zero};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Open,
    Closed,
    Conditional,
}

/// Server daily-quest reset offset from UTC in seconds.
/// - JP / KR: UTC+9 (00:00 JST / KST = 15:00 UTC)
/// - TW / CN: UTC+8 (00:00 CST = 16:00 UTC)
/// - NA: UTC+0 (00:00 UTC = 16:00 PST / 17:00 PDT)
pub fn daily_reset_offset_seconds(region: Region) -> i64 {
    match region {
        Region::NA => 0,
        Region::JP | Region::KR => 9 * 3600,
        Region::TW | Region::CN => 8 * 3600,
    }
}

/// Sunday is zero. Daily-gate calendars use server daily reset midnight.
pub fn weekday(region: Region, ts: i64) -> u32 {
    let offset = i128::from(daily_reset_offset_seconds(region));
    ((i128::from(ts) + offset).div_euclid(86400) + 4).rem_euclid(7) as u32
}

fn eval_condition(
    region: Region,
    quest: &Quest,
    now: i64,
    day: u32,
    kind: &str,
    target_id: i64,
    value: i64,
) -> Availability {
    match kind {
        "none" => Availability::Open,
        "date" => {
            if value > 0 && now < value {
                Availability::Closed
            } else {
                Availability::Open
            }
        }
        "weekdays" => {
            if target_id & (1 << (day + 1)) == 0 {
                Availability::Closed
            } else {
                Availability::Open
            }
        }
        "weekday" => {
            if day != weekday(region, quest.opened_at) {
                Availability::Closed
            } else {
                Availability::Open
            }
        }
        _ => Availability::Conditional,
    }
}

pub fn availability(region: Region, quest: &Quest, now: i64) -> Availability {
    if now < quest.opened_at || now >= quest.closed_at {
        return Availability::Closed;
    }
    let day = weekday(region, now);
    let active_overwrites: Vec<&ReleaseOverwrite> = quest
        .release_overwrites
        .iter()
        .filter(|rule| {
            rule.started_at.is_none_or(|start| start <= now)
                && rule.ended_at.is_none_or(|end| now < end)
        })
        .collect();
    if !active_overwrites.is_empty() {
        let max_priority = active_overwrites
            .iter()
            .map(|r| r.priority.unwrap_or(0))
            .max()
            .unwrap_or(0);
        let mut state = Availability::Open;
        for rule in active_overwrites
            .into_iter()
            .filter(|r| r.priority.unwrap_or(0) == max_priority)
        {
            let Some(kind) = rule.cond_type.as_deref() else {
                return Availability::Conditional;
            };
            match eval_condition(
                region,
                quest,
                now,
                day,
                kind,
                rule.cond_id.unwrap_or(0),
                rule.cond_num.unwrap_or(0),
            ) {
                Availability::Closed => return Availability::Closed,
                Availability::Conditional => state = Availability::Conditional,
                Availability::Open => {}
            }
        }
        return state;
    }
    let mut state = Availability::Open;
    for condition in &quest.release_conditions {
        match eval_condition(
            region,
            quest,
            now,
            day,
            condition.kind.as_str(),
            condition.target_id,
            condition.value,
        ) {
            Availability::Closed => return Availability::Closed,
            Availability::Conditional => state = Availability::Conditional,
            Availability::Open => {}
        }
    }
    state
}

pub struct Listing<'a> {
    pub quest: &'a Quest,
    pub availability: Availability,
}
fn open_quests<'a>(
    game: &'a GameData,
    now: i64,
    select: impl Fn(&War) -> bool,
) -> Vec<Listing<'a>> {
    let mut by_id = BTreeMap::new();
    for war in game.wars.values().filter(|w| select(w)) {
        for q in war.spots.iter().flat_map(|spot| &spot.quests) {
            let state = availability(game.region, q, now);
            if state != Availability::Closed {
                by_id.entry(q.id).or_insert(Listing {
                    quest: q,
                    availability: state,
                });
            }
        }
    }
    by_id.into_values().collect()
}
fn is_limited_event_war(war: &War) -> bool {
    if war.id == 1002 {
        return false;
    }
    if war.flags.iter().any(|f| f == "mainScenario" || f == "shop") {
        return false;
    }
    war.flags.is_empty() || war.flags.iter().any(|f| f == "isEvent")
}
pub fn event_quests(game: &GameData, now: i64) -> Vec<Listing<'_>> {
    let ongoing: Vec<_> = game
        .events
        .values()
        .filter(|e| {
            e.started_at <= now
                && now < e.ended_at
                && (e.kind.is_empty() || matches!(e.kind.as_str(), "eventQuest" | "warBoard"))
        })
        .collect();
    open_quests(game, now, |w| {
        is_limited_event_war(w)
            && ongoing
                .iter()
                .any(|e| e.war_ids.contains(&w.id) || w.event_id == e.id)
    })
}
pub fn daily_quests(game: &GameData, now: i64) -> Vec<Listing<'_>> {
    open_quests(game, now, |w| w.id == 1002)
}
pub fn free_quests(game: &GameData, now: i64) -> Vec<Listing<'_>> {
    open_quests(game, now, |w| {
        w.id != 1002 && (w.event_id == 0 || w.flags.iter().any(|f| f == "mainScenario"))
    })
    .into_iter()
    .filter(|entry| entry.quest.kind == "free")
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ratio {
    pub numerator: BigUint,
    pub denominator: BigUint,
}
impl Ratio {
    fn reduced(n: BigUint, d: BigUint) -> Self {
        let (mut a, mut b) = (n.clone(), d.clone());
        while !b.is_zero() {
            let next = a % &b;
            a = b;
            b = next;
        }
        Self {
            numerator: n / &a,
            denominator: d / a,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Yield {
    Known(Ratio),
    UnknownSamples,
    NoApCost,
}

/// Atlas dropCount counts stacks. Phase-level rows already aggregate all enemies.
/// Absence of an item row supplies no sample count for that item.
pub fn expected_per_ap(phase: &QuestSnapshot, item: Id) -> Yield {
    if phase.quest.consume_type != "ap" || phase.quest.consume == 0 {
        return Yield::NoApCost;
    }
    let mut matched = false;
    let mut sum = Ratio {
        numerator: BigUint::zero(),
        denominator: BigUint::one(),
    };
    for row in phase
        .drops
        .iter()
        .filter(|r| r.kind == "item" && r.object_id == item)
    {
        if row.runs == 0 {
            return Yield::UnknownSamples;
        }
        matched = true;
        let count = BigUint::from(row.num) * row.drop_count;
        let runs = BigUint::from(row.runs);
        sum = Ratio::reduced(
            &sum.numerator * &runs + count * &sum.denominator,
            sum.denominator * runs,
        );
    }
    if matched {
        Yield::Known(Ratio::reduced(
            sum.numerator,
            sum.denominator * phase.quest.consume,
        ))
    } else {
        Yield::UnknownSamples
    }
}
/// Includes explicit zero and unsampled item rows. Regions are never mixed.
pub fn material_quests<'a>(
    region: Region,
    phases: impl IntoIterator<Item = &'a QuestSnapshot>,
    item: Id,
) -> Vec<(&'a QuestSnapshot, Yield)> {
    let mut out: Vec<_> = phases
        .into_iter()
        .filter(|p| {
            p.region == region
                && p.drops
                    .iter()
                    .any(|r| r.kind == "item" && r.object_id == item)
        })
        .map(|p| (p, expected_per_ap(p, item)))
        .collect();
    out.sort_by(|(pa, a), (pb, b)| {
        let order = match (a, b) {
            (Yield::Known(a), Yield::Known(b)) => {
                (&b.numerator * &a.denominator).cmp(&(&a.numerator * &b.denominator))
            }
            (Yield::Known(_), _) => std::cmp::Ordering::Less,
            (_, Yield::Known(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        };
        order.then_with(|| (pa.quest.id, pa.phase).cmp(&(pb.quest.id, pb.phase)))
    });
    out
}
