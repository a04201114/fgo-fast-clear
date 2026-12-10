//! Bounded upgrade combinations applied to a copy of the actual failed encounter and replayed.
use anyhow::{ensure, Context, Result};
use fgo_constraints::{allows, check, Rules};
use fgo_domain::*;
use fgo_quest::{material_quests, Yield};
use fgo_simulator::{replay, Encounter, Replay};
use fgo_solver::{accepted, Near};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const LORE: Id = 6999;
pub const GRAIL: Id = 7999;
pub const QP: Id = 1;
const EMBER_EXP: u64 = 97_200;
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cost {
    pub items: Index<u64>,
    pub qp: u64,
    pub lores: u64,
    pub grails: u64,
    pub coins: Index<u64>,
    pub all_class_five_star_embers: u64,
}
fn add(n: &mut u64, v: u64) -> Result<()> {
    *n = n.checked_add(v).context("resource total overflow")?;
    Ok(())
}
impl Cost {
    fn item(&mut self, id: Id, n: u64) -> Result<()> {
        match id {
            LORE => add(&mut self.lores, n),
            GRAIL => add(&mut self.grails, n),
            QP => add(&mut self.qp, n),
            _ => add(self.items.entry(id).or_default(), n),
        }
    }
    fn recipe(&mut self, r: &Recipe) -> Result<()> {
        add(&mut self.qp, r.qp)?;
        for x in &r.items {
            self.item(x.item.id, x.amount)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Balance {
    pub owned: Option<u64>,
    pub needed: u64,
    pub missing: Option<u64>,
    pub remaining: Option<u64>,
}
pub fn balance(owned: Option<u64>, needed: u64) -> Balance {
    Balance {
        owned,
        needed,
        missing: if needed == 0 {
            Some(0)
        } else {
            owned.map(|v| needed.saturating_sub(v))
        },
        remaining: owned.map(|v| v.saturating_sub(needed)),
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Inventory {
    pub materials: Index<Balance>,
    pub qp: Balance,
    pub lores: Balance,
    pub grails: Balance,
    pub servant_coins: Index<Balance>,
    pub all_class_five_star_embers: Balance,
    pub availability: &'static str,
}
impl Cost {
    pub fn inventory(&self, p: &PlayerSnapshot, embers: Option<u64>) -> Inventory {
        let item = |id| p.items.get(&id).and_then(Field::value).copied();
        let embers = embers.or_else(|| p.all_class_five_star_embers.value().copied());
        let mut out = Inventory {
            materials: self
                .items
                .iter()
                .map(|(&id, &n)| (id, balance(item(id), n)))
                .collect(),
            qp: balance(item(QP), self.qp),
            lores: balance(item(LORE), self.lores),
            grails: balance(item(GRAIL), self.grails),
            servant_coins: self
                .coins
                .iter()
                .map(|(&id, &n)| {
                    (
                        id,
                        balance(p.coins.get(&id).and_then(Field::value).copied(), n),
                    )
                })
                .collect(),
            all_class_five_star_embers: balance(embers, self.all_class_five_star_embers),
            availability: "available",
        };
        let (shortage, unknown) = out
            .materials
            .values()
            .chain(out.servant_coins.values())
            .chain([
                &out.qp,
                &out.lores,
                &out.grails,
                &out.all_class_five_star_embers,
            ])
            .fold((false, false), |(short, unknown), b| {
                (
                    short || b.missing.is_some_and(|n| n > 0),
                    unknown || b.missing.is_none(),
                )
            });
        out.availability = if shortage {
            "missing"
        } else if unknown {
            "unknown"
        } else {
            "available"
        };
        out
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub max_dimensions: usize,
    pub max_probes: usize,
    pub top: usize,
    pub ember_stock: Option<u64>,
    pub material_phases: Vec<(Id, u32)>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            max_dimensions: 2,
            max_probes: 5000,
            top: 20,
            ember_stock: None,
            material_phases: vec![],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Active(u8),
    Append(u8),
    Ascension,
    Grail,
    Level,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Upgrade {
    pub copy: String,
    pub kind: Kind,
    pub from: u32,
    pub to: u32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Farm {
    pub quest: Id,
    pub phase: u32,
    pub name: String,
    pub items_per_ap_numerator: String,
    pub items_per_ap_denominator: String,
    pub source: String,
    pub source_region: Region,
    pub runs: Option<u64>,
    pub quest_url: String,
}
#[derive(Serialize)]
pub struct Advice {
    pub upgrades: Vec<Upgrade>,
    pub cost: Cost,
    pub inventory: Inventory,
    pub farms: Index<Vec<Farm>>,
    pub replay: Replay,
    pub cost_assumptions: BTreeSet<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub options: Vec<Advice>,
    pub probes: usize,
    pub truncated: bool,
    pub diagnostics: BTreeSet<String>,
}
fn rank(a: &Advice) -> (bool, u64, u64, u64, usize, u64, u64, &Vec<Upgrade>) {
    (
        a.cost.lores > 0,
        a.cost.grails,
        a.cost.coins.values().sum(),
        a.cost.lores,
        a.upgrades.len(),
        a.cost.qp,
        a.cost.items.values().sum(),
        &a.upgrades,
    )
}
fn cap(s: &Servant, g: &GameData, asc: u32, grails: u32) -> Result<u32> {
    let n = s
        .limits
        .iter()
        .find(|l| l.limit_count == asc)
        .context("missing ascension cap")?
        .lv_max;
    if grails == 0 {
        return Ok(n);
    }
    let extra = grail_data(s, g, grails)?.add_lv_max;
    n.checked_add(extra).context("level cap overflow")
}
fn grail_data<'a>(s: &Servant, g: &'a GameData, i: u32) -> Result<&'a GrailCost> {
    g.constants
        .grail_cost
        .get(&s.training.rarity.context("missing rarity")?.to_string())
        .and_then(|m| m.get(&i.to_string()))
        .context("missing grail table")
}
#[derive(Clone)]
struct Proposal {
    box_: PlayerSnapshot,
    cost: Cost,
    changes: Vec<Upgrade>,
    assumptions: BTreeSet<String>,
}
impl Proposal {
    fn apply(&mut self, g: &GameData, copy: &str, kind: Kind, to: u32) -> Result<()> {
        let owned = self
            .box_
            .servants
            .get_mut(copy)
            .context("unknown upgrade copy")?;
        let s = &g.servants[&owned.card.id];
        let asc = owned.card.limit_count.value().copied().unwrap_or(0);
        let level = owned
            .card
            .level
            .value()
            .copied()
            .unwrap_or_else(|| s.minimum_level(Some(asc)));
        let grails = owned.grails.value().copied().unwrap_or(0);
        let from = match kind {
            Kind::Active(slot) | Kind::Append(slot) => {
                let append = matches!(kind, Kind::Append(_));
                let n = usize::from(slot - 1);
                let field = if append {
                    &mut owned.appends[n]
                } else {
                    &mut owned.skills[n]
                };
                let start = field.value().copied().unwrap_or(if append { 0 } else { 1 });
                ensure!(to > start && to <= 10, "invalid skill increase");
                let mut current = start;
                if !append {
                    ensure!(
                        s.skills.iter().any(|k| k.num == u32::from(slot)
                            && k.cond_limit_count <= asc
                            && k.cond_lv <= level),
                        "skill requires ascension"
                    );
                    current = current.max(1);
                }
                if append && current == 0 {
                    let a = s
                        .append_passive
                        .iter()
                        .find(|a| a.num == 99 + u32::from(slot))
                        .context("unknown append")?;
                    ensure!(!a.unlock_materials.is_empty(), "missing coin recipe");
                    for x in &a.unlock_materials {
                        add(self.cost.coins.entry(s.id).or_default(), x.amount)?;
                    }
                    current = 1;
                }
                let table = if append {
                    &s.training.append_skill_materials
                } else {
                    &s.training.skill_materials
                };
                for i in current..to {
                    let recipe = table.get(&i).context("missing skill recipe")?;
                    if i == 9 {
                        ensure!(
                            recipe
                                .items
                                .iter()
                                .any(|x| x.item.id == LORE && x.amount > 0),
                            "missing level-10 Lore evidence"
                        );
                    }
                    self.cost.recipe(recipe)?;
                }
                *field = Field::UserSpecified(to);
                start
            }
            Kind::Ascension => {
                ensure!(
                    to == asc + 1 && to <= 4 && level >= cap(s, g, asc, grails)?,
                    "ascension requires current level cap"
                );
                self.cost.recipe(
                    s.training
                        .ascension_materials
                        .get(&asc)
                        .context("missing ascension recipe")?,
                )?;
                owned.card.limit_count = Field::UserSpecified(to);
                for k in s.skills.iter().filter(|k| {
                    k.cond_limit_count == to && k.cond_quest_id == 0 && (1..=3).contains(&k.num)
                }) {
                    let sk = &mut owned.skills[(k.num - 1) as usize];
                    if sk.value() == Some(&0) {
                        *sk = Field::UserSpecified(1);
                    }
                }
                asc
            }
            Kind::Grail => {
                ensure!(
                    asc == 4 && to == grails + 1 && level >= cap(s, g, asc, grails)?,
                    "grail requires maximum level and final ascension"
                );
                let row = grail_data(s, g, to)?;
                add(&mut self.cost.qp, row.qp)?;
                add(&mut self.cost.grails, 1)?;
                if level >= 100 {
                    add(self.cost.coins.entry(s.id).or_default(), 30)?;
                }
                owned.grails = Field::UserSpecified(to);
                grails
            }
            Kind::Level => {
                let cap = cap(s, g, asc, grails)?;
                ensure!(level < to && to <= cap, "target outside current cap");
                let exp = &s.training.exp_growth;
                let threshold = |lv: u32| {
                    exp.get((lv - 1) as usize)
                        .copied()
                        .context("missing EXP growth")
                };
                let mut xp = self
                    .box_
                    .servant_exp
                    .get(copy)
                    .and_then(Field::value)
                    .copied()
                    .unwrap_or(threshold(level)?);
                if !self.box_.servant_exp.contains_key(copy) {
                    self.assumptions
                        .insert(format!("{copy}: EXP at start of level {level}"));
                }
                ensure!(
                    xp >= threshold(level)? && xp < threshold(level + 1)?,
                    "inconsistent current EXP"
                );
                let mut lv = level;
                let factor = match s.training.rarity {
                    Some(0 | 2) => 150,
                    Some(1) => 100,
                    Some(3) => 200,
                    Some(4) => 400,
                    Some(5) => 600,
                    _ => anyhow::bail!("unknown rarity"),
                };
                while lv < to {
                    let needed = threshold(to)?
                        .saturating_sub(xp)
                        .div_ceil(EMBER_EXP)
                        .min(20);
                    ensure!(needed > 0, "invalid EXP curve");
                    add(&mut self.cost.all_class_five_star_embers, needed)?;
                    add(
                        &mut self.cost.qp,
                        needed * factor * (100 + 30 * u64::from(lv - 1)) / 100,
                    )?;
                    xp = xp.saturating_add(needed * EMBER_EXP).min(threshold(cap)?);
                    lv = exp[..cap as usize].partition_point(|&v| v <= xp) as u32;
                }
                owned.card.level = Field::UserSpecified(lv);
                self.box_
                    .servant_exp
                    .insert(copy.into(), Field::UserSpecified(xp));
                self.assumptions
                    .insert("Normal success with ALL 5-star EXP cards, up to 20 per batch".into());
                self.changes.push(Upgrade {
                    copy: copy.into(),
                    kind,
                    from: level,
                    to: lv,
                });
                return Ok(());
            }
        };
        self.changes.push(Upgrade {
            copy: copy.into(),
            kind,
            from,
            to,
        });
        Ok(())
    }
}
fn farm(g: &GameData, phases: &[QuestSnapshot], id: Id) -> Vec<Farm> {
    use num_bigint::BigUint;
    use std::sync::LazyLock;
    const SOURCE:&str="https://github.com/chaldea-center/chaldea-data/blob/02058fc7d743965446b1ceaad6ac240b04e92048/dist/dropData.json";
    // Quest, exact items/AP numerator and denominator, sampled runs, recorded AP.
    static DOMUS: LazyLock<Index<Vec<[u64; 5]>>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../data/domus_drops.json"))
            .expect("validated bundled Domus matrix")
    });
    let permanent = |q: &Quest| {
        q.kind == "free"
            && q.after_clear == "repeatLast"
            && q.opened_at <= g.version.timestamp
            && q.closed_at > g.version.timestamp
            && g.wars
                .get(&q.war_id)
                .is_some_and(|w| w.event_id == 0 && w.id != 1002)
    };
    let url = |id, phase| {
        format!(
            "https://api.atlasacademy.io/nice/{}/quest/{id}/{phase}",
            g.region.code()
        )
    };
    let mut scores = BTreeMap::<Id, (BigUint, BigUint, Farm)>::new();
    if let Some(rows) = DOMUS.get(&id) {
        let quests: BTreeMap<_, _> = g
            .wars
            .values()
            .flat_map(|w| &w.spots)
            .flat_map(|s| &s.quests)
            .filter(|q| permanent(q))
            .map(|q| (q.id, q))
            .collect();
        for &[quest, n, d, runs, ap] in rows {
            let Some(q) = quests.get(&(quest as Id)) else {
                continue;
            };
            let Some(&phase) = q.phases.last() else {
                continue;
            };
            if u64::from(q.consume) != ap {
                continue;
            }
            scores.insert(
                q.id,
                (
                    n.into(),
                    d.into(),
                    Farm {
                        quest: q.id,
                        phase,
                        name: q.name.clone(),
                        items_per_ap_numerator: n.to_string(),
                        items_per_ap_denominator: d.to_string(),
                        source: SOURCE.into(),
                        source_region: Region::JP,
                        runs: Some(runs),
                        quest_url: url(q.id, phase),
                    },
                ),
            );
        }
    }
    for (p, y) in material_quests(
        g.region,
        phases.iter().filter(|p| {
            p.version == g.version && permanent(&p.quest) && p.quest.phases.last() == Some(&p.phase)
        }),
        id,
    ) {
        if let Yield::Known(r) = y {
            scores.remove(&p.quest.id);
            if r.numerator == 0u32.into() {
                continue;
            }
            let source = url(p.quest.id, p.phase);
            let f = Farm {
                quest: p.quest.id,
                phase: p.phase,
                name: p.quest.name.clone(),
                items_per_ap_numerator: r.numerator.to_string(),
                items_per_ap_denominator: r.denominator.to_string(),
                source_region: g.region,
                runs: p
                    .drops
                    .iter()
                    .filter(|d| d.kind == "item" && d.object_id == id)
                    .map(|d| d.runs)
                    .min(),
                quest_url: source.clone(),
                source,
            };
            scores.insert(p.quest.id, (r.numerator, r.denominator, f));
        }
    }
    let mut ranked: Vec<_> = scores.into_values().collect();
    ranked.sort_by(|a, b| {
        (&b.0 * &a.1)
            .cmp(&(&a.0 * &b.1))
            .then(a.2.quest.cmp(&b.2.quest))
    });
    ranked.into_iter().take(3).map(|(_, _, f)| f).collect()
}
pub fn advise(
    env: &Encounter<'_>,
    candidate: &Near,
    r: &Rules,
    opt: &Options,
    phases: &[QuestSnapshot],
) -> Result<Report> {
    ensure!(
        (1..=6).contains(&opt.max_dimensions)
            && (1..=50000).contains(&opt.max_probes)
            && (1..=1000).contains(&opt.top),
        "invalid advisor limits"
    );
    ensure!(
        allows(r, &candidate.script)
            && check(env.game, env.player, &candidate.party, r)?
                .violations
                .is_empty(),
        "candidate violates party or action constraints"
    );
    let initial = replay(env, &candidate.party, &candidate.script)?;
    ensure!(
        !initial.cleared && initial.deficit.as_ref() == Some(&candidate.deficit),
        "candidate no longer has its reported replay deficit"
    );
    let mut axes = Vec::new();
    for m in candidate.party.slots.iter().flatten() {
        if let Unit::Owned { copy, .. } = &m.unit {
            let mut kinds = vec![Kind::Append(2), Kind::Ascension, Kind::Grail, Kind::Level];
            let catalog = &env.game.servants[&env.player.servants[copy].card.id];
            for a in catalog
                .append_passive
                .iter()
                .filter(|a| matches!(a.num, 102 | 104))
            {
                kinds.push(Kind::Append((a.num - 99) as u8));
            }
            for t in &candidate.script.turns {
                for a in &t.actions {
                    if let Action::Skill { skill, .. } = a {
                        let k = Kind::Active(*skill);
                        if !kinds.contains(&k) {
                            kinds.insert(0, k);
                        }
                    }
                }
            }
            for k in kinds {
                axes.push((copy.clone(), k));
            }
        }
    }
    let mut report = Report {
        options: vec![],
        probes: 0,
        truncated: false,
        diagnostics: Default::default(),
    };
    let mut participating = env.player.clone();
    participating
        .servants
        .retain(|copy, _| axes.iter().any(|(id, _)| id == copy));
    participating.equips.retain(|key, _| {
        candidate
            .party
            .slots
            .iter()
            .flatten()
            .any(|m| matches!(&m.unit,Unit::Owned{ce:Some(ce),..} if ce==key))
    });
    participating.unclassified.clear();
    let initial = Proposal {
        box_: participating,
        cost: Default::default(),
        changes: vec![],
        assumptions: Default::default(),
    };
    let mut queue = std::collections::VecDeque::from([initial]);
    let mut visited = BTreeSet::new();
    while let Some(base) = queue.pop_front() {
        for (copy, k) in &axes {
            let a = &base.box_.servants[copy];
            let s = &env.game.servants[&a.card.id];
            let asc = a.card.limit_count.value().copied().unwrap_or(0);
            let grails = a.grails.value().copied().unwrap_or(0);
            if base.changes.iter().any(|u| {
                &u.copy == copy
                    && &u.kind == k
                    && !matches!(k, Kind::Level | Kind::Ascension | Kind::Grail)
            }) {
                continue;
            }
            let (start, end) = match *k {
                Kind::Active(i) => (a.skills[(i - 1) as usize].value().copied().unwrap_or(1), 10),
                Kind::Append(i) => (
                    a.appends[(i - 1) as usize].value().copied().unwrap_or(0),
                    10,
                ),
                Kind::Ascension => (asc, (asc + 1).min(4)),
                Kind::Grail => (grails, grails + 1),
                Kind::Level => (
                    a.card
                        .level
                        .value()
                        .copied()
                        .unwrap_or_else(|| s.minimum_level(Some(asc))),
                    cap(s, env.game, asc, grails)
                        .unwrap_or(0)
                        .min(s.atk_growth.len() as u32),
                ),
            };
            for to in start.saturating_add(1)..=end {
                let mut next = base.clone();
                if let Err(e) = next.apply(env.game, copy, k.clone(), to) {
                    report.diagnostics.insert(e.to_string());
                    continue;
                }
                let mut signature = BTreeMap::new();
                for u in &next.changes {
                    signature.insert((u.copy.clone(), u.kind.clone()), u.to);
                }
                if !visited.insert(signature) {
                    continue;
                }
                if report.probes >= opt.max_probes {
                    report.truncated = true;
                    break;
                }
                report.probes += 1;
                let encounter = Encounter {
                    player: &next.box_,
                    ..*env
                };
                let out = match replay(&encounter, &candidate.party, &candidate.script) {
                    Ok(r) => r,
                    Err(e) => {
                        report.diagnostics.insert(e.to_string());
                        continue;
                    }
                };
                if accepted(&out, r) {
                    let inventory = next.cost.inventory(env.player, opt.ember_stock);
                    let farms = inventory
                        .materials
                        .iter()
                        .filter(|(_, b)| b.missing.is_some_and(|n| n > 0))
                        .map(|(&id, _)| (id, farm(env.game, phases, id)))
                        .collect();
                    report.options.push(Advice {
                        upgrades: next.changes,
                        cost: next.cost,
                        inventory,
                        farms,
                        replay: out,
                        cost_assumptions: next.assumptions,
                    });
                    break;
                } else if next.changes.len() < opt.max_dimensions {
                    queue.push_back(next);
                }
            }
            if report.truncated {
                break;
            }
        }
        if report.truncated {
            break;
        }
    }
    report.options.sort_by(|a, b| rank(a).cmp(&rank(b)));
    // Drop strictly larger training vectors whenever a verified subset already succeeds.
    let mut front = Vec::<Advice>::new();
    for a in report.options {
        if !front.iter().any(|b| {
            b.upgrades.iter().all(|u| {
                a.upgrades
                    .iter()
                    .any(|v| u.copy == v.copy && u.kind == v.kind && u.to <= v.to)
            })
        }) {
            front.push(a);
        }
    }
    front.truncate(opt.top);
    report.options = front;
    Ok(report)
}
