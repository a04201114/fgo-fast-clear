use anyhow::{ensure, Context, Result};
use fgo_constraints::{allows, check, Bonuses, Mode, Rules};
use fgo_domain::*;
use fgo_simulator::{replay, Deficit, Encounter, Replay};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct SearchControl {
    cancelled: Option<Arc<AtomicBool>>,
    deadline: Option<Instant>,
}

impl SearchControl {
    pub fn timed(cancelled: Arc<AtomicBool>, timeout: Duration) -> Self {
        Self {
            cancelled: Some(cancelled),
            deadline: Some(Instant::now() + timeout),
        }
    }

    pub fn check(&self) -> Result<()> {
        ensure!(
            !self
                .cancelled
                .as_ref()
                .is_some_and(|c| c.load(Ordering::Relaxed)),
            "search cancelled"
        );
        ensure!(
            !self.deadline.is_some_and(|d| Instant::now() >= d),
            "search timed out"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    #[serde(skip)]
    pub control: SearchControl,
    /// Explicit alternatives for each of six slots, including null for an empty slot.
    pub positions: Option<[Vec<Option<Member>>; 6]>,
    pub parties: Vec<Party>,
    pub scripts: Vec<Script>,
    pub supports: Vec<Member>,
    pub copies: Option<BTreeSet<String>>,
    pub team_size: usize,
    pub mystic_code: Option<Id>,
    pub top: usize,
    pub max_turns: usize,
    pub max_parties: usize,
    pub skeleton_nodes: usize,
    pub nodes_per_party: usize,
    pub prep_per_turn: usize,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            control: SearchControl::default(),
            positions: None,
            parties: vec![],
            scripts: vec![],
            supports: vec![],
            copies: None,
            team_size: 3,
            mystic_code: None,
            top: 10,
            max_turns: 3,
            max_parties: 128,
            skeleton_nodes: 200_000,
            nodes_per_party: 3000,
            prep_per_turn: 3,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pruned {
    pub turn: usize,
    pub index: usize,
    pub action: Action,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Ranked {
    pub party: Party,
    pub script: Script,
    pub replay: Replay,
    pub bonuses: Bonuses,
    pub deleted: Vec<Pruned>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Near {
    pub party: Party,
    pub script: Script,
    pub deficit: Deficit,
}
#[derive(Default, Debug, Serialize)]
pub struct Stats {
    pub parties: usize,
    pub skeleton_pruned: usize,
    pub np_pruned: usize,
    pub replayed: usize,
    pub budget_reached: bool,
    pub diagnostics: BTreeSet<String>,
}
#[derive(Serialize)]
pub struct Results {
    pub plans: Vec<Ranked>,
    pub near: Vec<Near>,
    pub stats: Stats,
}
fn lineup_key(p: &Party) -> String {
    serde_json::to_string(p).expect("serializable lineup")
}
struct Skeletons<'a> {
    control: &'a SearchControl,
    positions: &'a [Vec<Option<Member>>; 6],
    events: [Vec<u8>; 6],
    min: u8,
    max: u8,
    limit: usize,
    node_limit: usize,
}
#[derive(Default)]
struct Population {
    parties: Vec<Party>,
    visited: usize,
    limited: bool,
}
impl Skeletons<'_> {
    fn collect(&self, i: usize, p: &mut Party, events: u8, out: &mut Population) {
        if events > self.max || events + ((6 - i) as u8) < self.min {
            return;
        }
        if i == 6 {
            out.parties.push(p.clone());
            return;
        }
        for (member, bonus) in self.positions[i].iter().zip(&self.events[i]) {
            if self.control.check().is_err() {
                out.limited = true;
                return;
            }
            if out.visited >= self.node_limit || out.parties.len() >= self.limit {
                out.limited = true;
                return;
            }
            out.visited += 1;
            if let Some(m) = member {
                let duplicate = p.slots[..i]
                    .iter()
                    .flatten()
                    .any(|x| match (&x.unit, &m.unit) {
                        (Unit::Owned { copy: a, ce: ac }, Unit::Owned { copy: b, ce: bc }) => {
                            a == b || ac.is_some() && ac == bc
                        }
                        (Unit::Support { .. }, Unit::Support { .. }) => true,
                        _ => false,
                    });
                if duplicate {
                    continue;
                }
            }
            p.slots[i] = member.clone();
            self.collect(i + 1, p, events + bonus, out);
            if out.limited {
                return;
            }
        }
    }
}
fn parties(
    env: &Encounter<'_>,
    req: &Search,
    r: &Rules,
    minimum: u8,
    maximum: u8,
) -> Result<Population> {
    if !req.parties.is_empty() {
        let mut pool = Population::default();
        for party in &req.parties {
            req.control.check()?;
            if minimum == maximum
                && check(env.game, env.player, party, r)?.bonuses.event_slots != minimum
            {
                continue;
            }
            if pool.parties.len() == req.max_parties {
                pool.limited = true;
                break;
            }
            pool.parties.push(party.clone());
        }
        return Ok(pool);
    }
    let generated;
    let positions = if let Some(p) = &req.positions {
        p
    } else {
        let mut members: Vec<_> = req.supports.iter().cloned().map(Some).collect();
        for (copy, owned) in &env.player.servants {
            req.control.check()?;
            if req.copies.as_ref().is_some_and(|set| !set.contains(copy)) {
                continue;
            }
            let s = env
                .game
                .servants
                .get(&owned.card.id)
                .context("unknown owned servant")?;
            for np in s
                .noble_phantasms
                .iter()
                .filter(|n| n.num.unwrap_or(1) == 1 && n.cond_quest_id == 0)
            {
                for ce in env
                    .player
                    .equips
                    .keys()
                    .map(|x| Some(x.clone()))
                    .chain([None])
                {
                    req.control.check()?;
                    members.push(Some(Member {
                        unit: Unit::Owned {
                            copy: copy.clone(),
                            ce,
                        },
                        np: np.id,
                        skill_ids: [None; 3],
                        appearance: None,
                    }));
                }
            }
        }
        let eligible = env
            .player
            .servants
            .iter()
            .filter(|(id, _)| req.copies.as_ref().is_none_or(|set| set.contains(*id)))
            .map(|(_, s)| s.card.id)
            .collect::<BTreeSet<_>>();
        let n = req
            .team_size
            .max(usize::from(r.event_slots))
            .min(eligible.len() + usize::from(!req.supports.is_empty()));
        generated = std::array::from_fn(|i| {
            if i >= 3 {
                if let Some(lock) = r.rear.get(&((i - 2) as u8)) {
                    return members.iter().filter(|x|matches!(x,Some(Member{unit:Unit::Owned{copy,..},..}) if copy==lock)).cloned().collect();
                }
            }
            if i < n {
                members.clone()
            } else {
                vec![None]
            }
        });
        &generated
    };
    let mut out = Population::default();
    let mut party = Party {
        mystic_code: req.mystic_code,
        ..Default::default()
    };
    if positions.iter().any(Vec::is_empty) {
        return Ok(out);
    }
    let mut stock = BTreeSet::new();
    let mut support_event = false;
    let mut cache = std::collections::BTreeMap::new();
    let mut flags: [Vec<u8>; 6] = Default::default();
    for (i, options) in positions.iter().enumerate() {
        for m in options {
            req.control.check()?;
            let mut flag = 0;
            if let Some(member) = m.as_ref().filter(|_| minimum != 0) {
                let load = member.load(env.player).context("unknown pool copy or CE")?;
                if let Some(ce) = load.equip {
                    let key = (
                        ce.id,
                        ce.limit_count.value().copied().unwrap_or(0),
                        load.support,
                    );
                    flag = if let Some(&value) = cache.get(&key) {
                        value
                    } else {
                        let mut one = Party::default();
                        one.slots[0] = Some(member.clone());
                        let value = check(env.game, env.player, &one, r)?.bonuses.event_slots;
                        cache.insert(key, value);
                        value
                    };
                }
            }
            if flag != 0 {
                match m.as_ref().map(|m| &m.unit) {
                    Some(Unit::Owned { ce: Some(id), .. }) => {
                        stock.insert(id);
                    }
                    Some(Unit::Support { .. }) => support_event = true,
                    _ => {}
                }
            }
            flags[i].push(flag);
        }
    }
    if stock.len() + usize::from(support_event) >= usize::from(minimum) {
        Skeletons {
            control: &req.control,
            positions,
            events: flags,
            min: minimum,
            max: maximum,
            limit: req.max_parties,
            node_limit: req.skeleton_nodes,
        }
        .collect(0, &mut party, 0, &mut out);
    }
    req.control.check()?;
    Ok(out)
}
/// Upper bound, ignoring target, cooldown and formation restrictions. Unknown effects keep the skeleton.
fn insufficient_gauge(env: &Encounter<'_>, party: &Party, request: &Search, r: &Rules) -> bool {
    if r.mode == Mode::FaceCards {
        return false;
    }
    let Ok(initial) = replay(env, party, &Script::default()) else {
        return false;
    };
    let mut available = u128::from(r.command_spells) * 10000;
    let mut max_refund = 0;
    for a in initial.party.iter().flatten() {
        available += u128::from(a.gauge);
        if !a.buffs.is_empty() {
            return false;
        }
        let s = &env.game.servants[&a.servant];
        if s.skills.iter().flat_map(|s| &s.functions).any(|f| {
            !matches!(
                f.func_type.as_str(),
                "gainNp" | "hastenNpturn" | "gainStar" | "gainHp"
            )
        }) {
            return false;
        }
        let Some(np) = s.noble_phantasms.iter().find(|n| n.id == a.np) else {
            return false;
        };
        if np
            .functions
            .iter()
            .any(|f| !f.func_type.starts_with("damageNp"))
        {
            return false;
        }
        let Ok(refund) = fgo_simulator::refund_ceiling(env.game, env.quest, np, a.np_level) else {
            return false;
        };
        max_refund = max_refund.max(refund);
        for f in s
            .skills
            .iter()
            .flat_map(|s| &s.functions)
            .filter(|f| f.func_type == "gainNp")
        {
            let max = f
                .svals
                .iter()
                .filter_map(|v| v.value)
                .max()
                .unwrap_or(0)
                .max(0) as u128;
            available += max * 3 * request.max_turns as u128;
        }
    }
    if party.mystic_code.is_some() || !initial.evidence.uncertainties.is_empty() {
        return false;
    }
    let net_per_wave = 10000u64.saturating_sub(max_refund);
    let required =
        10000 + u128::from(net_per_wave) * env.quest.stages.len().saturating_sub(1) as u128;
    available < required
}
pub fn accepted(out: &Replay, r: &Rules) -> bool {
    out.cleared
        && (r.max_failure_percent.is_none_or(|n| n == 100) || out.zero_random)
        && (r.mode == Mode::FaceCards
            || out.evidence.face_cards == 0 && out.evidence.uncertainties.is_empty())
}
pub fn minimize(
    env: &Encounter<'_>,
    party: &Party,
    script: &Script,
    r: &Rules,
    result: Replay,
) -> (Script, Replay, Vec<Pruned>) {
    minimize_controlled(env, party, script, r, result, &SearchControl::default())
}

fn minimize_controlled(
    env: &Encounter<'_>,
    party: &Party,
    script: &Script,
    r: &Rules,
    mut result: Replay,
    control: &SearchControl,
) -> (Script, Replay, Vec<Pruned>) {
    let mut script = script.clone();
    let mut log = Vec::new();
    loop {
        let mut changed = false;
        for turn in 0..script.turns.len() {
            let mut i = 0;
            while i < script.turns[turn].actions.len() {
                if control.check().is_err() {
                    return (script, result, log);
                }
                let mut proposal = script.clone();
                let action = proposal.turns[turn].actions.remove(i);
                if let Ok(next) = replay(env, party, &proposal) {
                    if accepted(&next, r)
                        && next.evidence.face_cards <= result.evidence.face_cards
                        && next
                            .evidence
                            .assumptions
                            .is_subset(&result.evidence.assumptions)
                        && next
                            .evidence
                            .uncertainties
                            .is_subset(&result.evidence.uncertainties)
                        && next.milliseconds <= result.milliseconds
                    {
                        log.push(Pruned{
                            turn: turn+1, index:i,action,
                            reason:format!("Replayed {} waves at 0.9x with {} face cards. Duration {} to {} ms.",next.evidence.waves_cleared,next.evidence.face_cards,result.milliseconds,next.milliseconds)
                        });
                        script = proposal;
                        result = next;
                        changed = true;
                        continue;
                    }
                }
                i += 1;
            }
        }
        if !changed {
            break;
        }
    }
    (script, result, log)
}
struct Explorer<'a, 'b> {
    env: &'a Encounter<'b>,
    party: &'a Party,
    req: &'a Search,
    rules: &'a Rules,
    bonus: Bonuses,
    plans: Vec<Ranked>,
    near: Vec<Near>,
    stats: Stats,
}
impl Explorer<'_, '_> {
    fn cap(&mut self) -> bool {
        if self.stats.replayed >= self.req.nodes_per_party || self.req.control.check().is_err() {
            self.stats.budget_reached = true;
            true
        } else {
            false
        }
    }
    fn attempt(&mut self, script: &Script) -> Option<Replay> {
        if self.cap() || !allows(self.rules, script) {
            return None;
        }
        self.stats.replayed += 1;
        match replay(self.env, self.party, script) {
            Ok(out) => Some(out),
            Err(e) => {
                if self.stats.diagnostics.len() < 24 {
                    self.stats.diagnostics.insert(e.to_string());
                }
                None
            }
        }
    }
    fn record(&mut self, script: &Script, out: Replay) {
        if accepted(&out, self.rules) {
            let (s, result, deleted) = minimize_controlled(
                self.env,
                self.party,
                script,
                self.rules,
                out,
                &self.req.control,
            );
            if !self.plans.iter().any(|p| p.script == s) {
                self.plans.push(Ranked {
                    party: self.party.clone(),
                    script: s,
                    replay: result,
                    bonuses: self.bonus.clone(),
                    deleted,
                });
            }
        } else if let Some(mut d) = out.deficit {
            let mut full = script.clone();
            let last = full.turns.last().map_or(0, |t| t.wave);
            let waves = self.env.quest.stages.len() as u32;
            if last < waves {
                if matches!(d, Deficit::Waves { .. })
                    || full.turns.len() + (waves - last) as usize > self.req.max_turns
                {
                    return;
                }
                let seats: Vec<u8> = out.party[..3]
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| s.as_ref().map(|_| i as u8 + 1))
                    .collect();
                if seats.is_empty() {
                    return;
                }
                for wave in last + 1..=waves {
                    let seat = seats[(wave - 1) as usize % seats.len()];
                    full.turns.push(Turn {
                        wave,
                        actions: vec![Action::Np { seat }],
                    });
                }
                let Some(verified) = self.attempt(&full).and_then(|r| r.deficit) else {
                    return;
                };
                d = verified;
            }
            self.near.push(Near {
                party: self.party.clone(),
                script: full,
                deficit: d,
            });
        }
    }
    fn turn(&mut self, mut script: Script, wave: u32) {
        if script.turns.len() >= self.req.max_turns || self.cap() {
            return;
        }
        script.turns.push(Turn {
            wave,
            actions: vec![],
        });
        self.prepare(script, 0);
    }
    fn attack(&mut self, script: &Script, seat: u8, depth: u8, follow: Option<u8>) {
        if self.cap() {
            return;
        }
        let mut candidate = script.clone();
        let t = candidate.turns.last_mut().unwrap();
        t.actions.push(Action::Np { seat });
        if let Some(n) = follow {
            t.actions.push(Action::FaceCards { count: n });
        }
        let Some(out) = self.attempt(&candidate) else {
            return;
        };
        let completed = out.evidence.waves_cleared;
        let next = matches!(
            out.deficit,
            Some(Deficit::EnemyHp { .. } | Deficit::Waves { .. })
        );
        let remains = matches!(out.deficit, Some(Deficit::EnemyHp { .. }));
        self.record(&candidate, out);
        if next {
            self.turn(candidate.clone(), completed as u32 + 1);
        }
        if remains && depth < 3 && follow.is_none() {
            for s in 1..=3 {
                self.attack(&candidate, s, depth + 1, None);
            }
        }
        if remains && follow.is_none() && self.rules.mode == Mode::FaceCards && depth < 3 {
            self.attack(script, seat, depth, Some(3 - depth));
        }
    }
    fn prepare(&mut self, script: Script, depth: usize) {
        if self.cap() {
            return;
        }
        for seat in 1..=3 {
            self.attack(&script, seat, 1, None);
        }
        if depth >= self.req.prep_per_turn || self.cap() {
            return;
        }
        let mut base = script.clone();
        base.turns.last_mut().unwrap().actions.push(Action::NoOp);
        let Some(snapshot) = self.attempt(&base) else {
            return;
        };
        let mut extra = Vec::new();
        for (i, a) in snapshot.party[..3].iter().enumerate() {
            if let Some(a) = a {
                let seat = (i + 1) as u8;
                for k in &self.env.game.servants[&a.servant].skills {
                    if !(1..=3).contains(&k.num) {
                        continue;
                    }
                    for targets in target_options(k) {
                        extra.push(Action::Skill {
                            seat,
                            skill: k.num as u8,
                            targets,
                        });
                    }
                }
                if self.rules.command_spells > 0 {
                    extra.push(Action::Spell { seat });
                }
                if !self.rules.ban_swap && self.party.mystic_code.is_some() {
                    for back in 1..=3 {
                        if snapshot.party[back as usize + 2].is_some() {
                            extra.push(Action::Swap { front: seat, back });
                        }
                    }
                }
            }
        }
        if let Some(mc) = self
            .party
            .mystic_code
            .and_then(|id| self.env.game.mystic_codes.get(&id))
        {
            for (i, k) in mc.skills.iter().take(3).enumerate() {
                for ts in target_options(k) {
                    extra.push(Action::Master {
                        skill: (i + 1) as u8,
                        target: ts.into_iter().next(),
                    });
                }
            }
        }
        if let Some(stage) = self
            .env
            .quest
            .stages
            .get(script.turns.last().unwrap().wave as usize - 1)
        {
            for i in 2..=stage.enemies.len().min(3) {
                extra.push(Action::Target { enemy: i as u8 });
            }
        }
        let mut seen = BTreeSet::new();
        for a in extra {
            if self.cap() {
                break;
            }
            if !seen.insert(a.clone()) || script.turns.last().unwrap().actions.last() == Some(&a) {
                continue;
            }
            let mut next = script.clone();
            next.turns.last_mut().unwrap().actions.push(a);
            if self.attempt(&next).is_some() {
                self.prepare(next, depth + 1);
            }
        }
    }
}
fn target_options(k: &Skill) -> Vec<Vec<Target>> {
    let choices = k
        .script
        .get("SelectAddInfo")
        .and_then(|a| a.get(0))
        .and_then(|a| a.get("btn"))
        .and_then(|a| a.as_array())
        .map_or(0, Vec::len);
    let opts = match choices {
        2 => vec![Target::Ch2A, Target::Ch2B],
        3 => vec![Target::Ch3A, Target::Ch3B, Target::Ch3C],
        _ if k
            .functions
            .iter()
            .any(|f| f.func_type == "transformServant") =>
        {
            vec![Target::Transform]
        }
        _ => vec![],
    };
    let allies = if k.functions.iter().any(|f| f.func_target_type == "ptOne") {
        vec![
            vec![Target::Ally1],
            vec![Target::Ally2],
            vec![Target::Ally3],
        ]
    } else {
        vec![vec![]]
    };
    if opts.is_empty() {
        return allies;
    }
    allies
        .into_iter()
        .flat_map(|a| {
            opts.iter().map(move |t| {
                let mut a = a.clone();
                a.push(t.clone());
                a
            })
        })
        .collect()
}
fn one(env: &Encounter<'_>, p: &Party, req: &Search, r: &Rules, prune: bool) -> Result<Results> {
    req.control.check()?;
    let c = check(env.game, env.player, p, r)?;
    let mut x = Explorer {
        env,
        party: p,
        req,
        rules: r,
        bonus: c.bonuses,
        plans: vec![],
        near: vec![],
        stats: Stats {
            parties: 1,
            ..Default::default()
        },
    };
    let invalid = !c.violations.is_empty();
    if prune && invalid {
        x.stats.skeleton_pruned = 1;
    } else if prune && insufficient_gauge(env, p, req, r) {
        x.stats.np_pruned = 1;
        let baseline = Script {
            turns: (1..=env.quest.stages.len() as u32)
                .map(|wave| Turn {
                    wave,
                    actions: vec![Action::Np { seat: 1 }],
                })
                .collect(),
        };
        if let Some(out) = x.attempt(&baseline) {
            if out.deficit.is_some() {
                x.record(&baseline, out);
            }
        }
    } else if req.scripts.is_empty() {
        x.turn(Script::default(), 1)
    } else {
        for script in &req.scripts {
            req.control.check()?;
            if script.turns.len() <= req.max_turns {
                if let Some(out) = x.attempt(script) {
                    x.record(script, out);
                }
            }
        }
    }
    if invalid {
        x.plans.clear();
        x.near.clear();
    }
    req.control.check()?;
    x.stats.diagnostics.extend(c.violations);
    Ok(Results {
        plans: x.plans,
        near: x.near,
        stats: x.stats,
    })
}
pub fn solve(env: &Encounter<'_>, req: &Search, r: &Rules) -> Result<Results> {
    search(env, req, r, true, true)
}
/// Serial/no-pruning reference runs through the same replay, constraint and ranking paths.
pub fn search(
    env: &Encounter<'_>,
    req: &Search,
    r: &Rules,
    prune: bool,
    parallel: bool,
) -> Result<Results> {
    validate_limits(req)?;
    r.validate()?;
    let pool = parties(env, req, r, if prune { r.event_slots } else { 0 }, 6)?;
    let ps = pool.parties;
    let worker = |p: &Party| one(env, p, req, r, prune);
    let batches: Vec<_> = if parallel {
        ps.par_iter().map(worker).collect()
    } else {
        ps.iter().map(worker).collect()
    };
    let mut all = Results {
        plans: vec![],
        near: vec![],
        stats: Stats {
            budget_reached: pool.limited,
            ..Default::default()
        },
    };
    for b in batches {
        let b = b?;
        all.plans.extend(b.plans);
        all.near.extend(b.near);
        all.stats.parties += b.stats.parties;
        all.stats.replayed += b.stats.replayed;
        all.stats.skeleton_pruned += b.stats.skeleton_pruned;
        all.stats.np_pruned += b.stats.np_pruned;
        all.stats.budget_reached |= b.stats.budget_reached;
        all.stats.diagnostics.extend(b.stats.diagnostics);
    }
    all.plans.sort_by_cached_key(|p| {
        (
            p.replay.milliseconds,
            std::cmp::Reverse(p.replay.zero_random),
            std::cmp::Reverse(p.bonuses.event_slots),
            lineup_key(&p.party),
            p.script.clone(),
        )
    });
    all.plans
        .dedup_by(|a, b| a.script == b.script && lineup_key(&a.party) == lineup_key(&b.party));
    all.plans.truncate(req.top);
    all.near.sort_by_cached_key(|n| {
        let d = match n.deficit {
            Deficit::EnemyHp { remaining } => (0, remaining),
            Deficit::Gauge { missing, .. } => (1, missing),
            Deficit::Waves { remaining } => (2, remaining as u64),
        };
        (d, lineup_key(&n.party), n.script.clone())
    });
    all.near.truncate(req.top);
    Ok(all)
}
#[derive(Serialize)]
pub struct Comparison {
    pub six: Option<Ranked>,
    pub five: Option<Ranked>,
    pub five_minus_six_seconds: Option<f64>,
    pub five_minus_six_runs_per_hour: Option<f64>,
    pub budget_reached: bool,
}
fn validate_limits(req: &Search) -> Result<()> {
    req.control.check()?;
    ensure!(
        (1..=1000).contains(&req.top)
            && (1..=20).contains(&req.max_turns)
            && (1..=6).contains(&req.team_size)
            && (1..=10000).contains(&req.max_parties)
            && (1..=5_000_000).contains(&req.skeleton_nodes)
            && (1..=100000).contains(&req.nodes_per_party)
            && req.prep_per_turn <= 12,
        "invalid search limits"
    );
    Ok(())
}
pub fn compare(env: &Encounter<'_>, req: &Search, r: &Rules) -> Result<Comparison> {
    validate_limits(req)?;
    r.validate()?;
    let mut exact = Vec::new();
    let mut limited = false;
    for n in [6, 5] {
        let mut rule = r.clone();
        rule.event_slots = n;
        let mut q = req.clone();
        if q.positions.is_none() && q.parties.is_empty() {
            q.team_size = 6;
        }
        let p = parties(env, &q, &rule, n, n)?;
        limited |= p.limited;
        let mut selected = Vec::new();
        for party in p.parties {
            if check(env.game, env.player, &party, &rule)?
                .bonuses
                .event_slots
                == n
            {
                selected.push(party)
            }
        }
        if selected.is_empty() {
            exact.push(None)
        } else {
            q.parties = selected;
            q.top = 1;
            let result = solve(env, &q, &rule)?;
            limited |= result.stats.budget_reached;
            exact.push(result.plans.into_iter().next());
        }
    }
    let five = exact.pop().unwrap();
    let six = exact.pop().unwrap();
    let pair = five.as_ref().zip(six.as_ref());
    Ok(Comparison {
        five_minus_six_seconds: pair.map(|(a, b)| a.replay.seconds - b.replay.seconds),
        five_minus_six_runs_per_hour: pair
            .and_then(|(a, b)| Some(a.replay.runs_per_hour? - b.replay.runs_per_hour?)),
        five,
        six,
        budget_reached: limited,
    })
}
