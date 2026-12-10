use super::*;
use fgo_domain::Action::{CardsBefore, FaceCards, Master, NoOp, Np, Spell, Swap};
use serde::Serialize;

/// Immutable, revision-matched inputs. The Box is never mutated by simulation or search.
pub struct Encounter<'a> {
    pub game: &'a GameData,
    pub player: &'a PlayerSnapshot,
    pub quest: &'a QuestSnapshot,
    pub timings: &'a BTreeMap<Animation, u32>,
    pub pacing: &'a Pacing,
    pub face_damage: u32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Modifier {
    pub kind: String,
    pub value: i32,
    pub card: Option<String>,
    pub target_trait: Option<i32>,
    pub turns: i32,
    pub uses: i32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Fighter {
    pub copy: Option<String>,
    pub original_slot: usize,
    pub servant: Id,
    pub attack: u32,
    pub np: Id,
    pub np_level: u32,
    pub gauge: u64,
    pub cooldowns: [u32; 3],
    pub buffs: Vec<Modifier>,
    pub appearance: Appearance,
    pub skill_levels: [u32; 3],
    pub level: u32,
    pub ascension: u32,
    pub reload_used: [bool; 3],
}
#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub turn: usize,
    pub wave: u32,
    pub action: Action,
    pub skipped: bool,
    pub milliseconds: u64,
    pub np: Option<WaveResult>,
    pub animation: Option<Timing>,
    pub front_gauges: [Option<u64>; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Deficit {
    Gauge { seat: u8, missing: u64 },
    EnemyHp { remaining: u64 },
    Waves { remaining: usize },
}
#[derive(Clone, Debug, Serialize)]
pub struct Replay {
    pub cleared: bool,
    pub zero_random: bool,
    pub milliseconds: u64,
    pub seconds: f64,
    pub runs_per_hour: Option<f64>,
    pub evidence: Evidence,
    pub deficit: Option<Deficit>,
    pub steps: Vec<Step>,
    /// The current six positions, including cooldowns and timed effects of moved copies.
    pub party: [Option<Fighter>; 6],
    pub master_cooldowns: [u32; 3],
    pub spells_used: u8,
    pub pacing: Pacing,
}
struct Battle<'a, 'b> {
    env: &'a Encounter<'b>,
    spec: &'a Party,
    actors: [Option<Fighter>; 6],
    master: [u32; 3],
    ev: Evidence,
    ms: u64,
    steps: Vec<Step>,
    stage: usize,
    enemies: Vec<Enemy>,
    enemy: usize,
    stars: u32,
    spells: u8,
}
fn idx(n: u8) -> Result<usize> {
    ensure!((1..=3).contains(&n), "position or skill must be 1..3");
    Ok(usize::from(n - 1))
}
fn assumed(f: &Field<u32>, fallback: u32, label: String, ev: &mut Evidence) -> u32 {
    let v = f.value().copied().unwrap_or(fallback);
    if matches!(f, Field::Missing | Field::Assumed(_)) {
        ev.assumptions.insert(format!("{label} = {v}"));
    }
    v
}
fn curve(c: &[u32], lv: u32) -> Result<u32> {
    c.get(lv.checked_sub(1).context("zero level")? as usize)
        .copied()
        .context("level outside growth curve")
}
fn sat_gauge(a: &mut Fighter, amount: u64) {
    let cap = match a.np_level {
        1 => 10000,
        2..=4 => 20000,
        _ => 30000,
    };
    a.gauge = a.gauge.saturating_add(amount).min(cap);
}
fn value_at(f: &NpFunction, level: u32) -> Result<&FunctionValue> {
    f.svals
        .get(level.checked_sub(1).context("locked skill")? as usize)
        .context("missing function level")
}
fn active_skill<'a>(s: &'a Servant, m: &Member, a: &Fighter, i: usize) -> Result<&'a Skill> {
    let mut choices = s.skills.iter().filter(|k| {
        k.num as usize == i + 1 && k.cond_limit_count <= a.ascension && k.cond_lv <= a.level
    });
    if let Some(id) = m.skill_ids[i] {
        return choices
            .find(|k| k.id == id)
            .context("selected skill unavailable");
    }
    let mut base = choices.filter(|k| k.cond_quest_id == 0);
    let k = base.next().context("skill not unlocked")?;
    if let Some(other) = base.next() {
        if k.functions
            .iter()
            .any(|f| f.func_type == "transformServant")
            && !other
                .functions
                .iter()
                .any(|f| f.func_type == "transformServant")
        {
            return Ok(if matches!(a.appearance, Appearance::Ascension(3)) {
                other
            } else {
                k
            });
        }
        bail!("select a skill variant explicitly");
    }
    Ok(k)
}
impl<'a, 'b> Battle<'a, 'b> {
    fn new(env: &'a Encounter<'b>, spec: &'a Party) -> Result<Self> {
        ensure!(
            env.quest.region == env.game.region
                && env.quest.version == env.game.version
                && env.player.region == env.game.region,
            "encounter revisions differ"
        );
        ensure!(
            !env.quest.stages.is_empty()
                && env
                    .quest
                    .stages
                    .iter()
                    .enumerate()
                    .all(|(i, s)| s.wave as usize == i + 1 && !s.enemies.is_empty()),
            "missing wave or enemy roster"
        );
        for stage in &env.quest.stages {
            let mut ids = BTreeSet::new();
            ensure!(
                stage
                    .enemies
                    .iter()
                    .all(|e| e.hp > 0 && e.deck == "enemy" && ids.insert(e.unique_id)),
                "invalid, reserve, or duplicate enemy"
            );
        }
        ensure!(
            constant(&env.game.constants, "ATTACK_RATE_RANDOM_MIN")? == 900,
            "0.9 minimum roll required"
        );
        let mut b = Self {
            env,
            spec,
            actors: Default::default(),
            master: [0; 3],
            ev: Evidence {
                minimum_roll_per_mille: 900,
                ..Default::default()
            },
            ms: env.pacing.run_ms.into(),
            steps: Vec::new(),
            stage: 0,
            enemies: env.quest.stages[0].enemies.clone(),
            enemy: 0,
            stars: 0,
            spells: 0,
        };
        for (i, m) in spec.slots.iter().enumerate() {
            let Some(m) = m else { continue };
            let l = m.load(env.player).context("unknown party copy")?;
            let owned = l.servant;
            let s = env
                .game
                .servants
                .get(&owned.card.id)
                .context("unknown servant")?;
            let np = s
                .noble_phantasms
                .iter()
                .find(|n| n.id == m.np)
                .context("unknown selected NP")?;
            if np.cond_quest_id != 0 {
                b.ev.assumptions.insert(format!(
                    "slot {} strengthened NP quest {} completed",
                    i + 1,
                    np.cond_quest_id
                ));
            }
            let mut read = |f: &Field<u32>, fallback, name| {
                assumed(f, fallback, format!("slot {} {name}", i + 1), &mut b.ev)
            };
            let asc = read(&owned.card.limit_count, 0, "ascension");
            let level = read(&owned.card.level, s.minimum_level(Some(asc)), "level");
            let mut attack = curve(&s.atk_growth, level)?
                .checked_add(read(&owned.fou_atk, 0, "Fou ATK"))
                .context("ATK overflow")?;
            let np_level = read(&owned.np_level, 1, "NP level");
            ensure!((1..=5).contains(&np_level), "invalid NP level");
            let mut ce_skills = Vec::new();
            if let Some(ce) = l.equip {
                let data = env.game.equips.get(&ce.id).context("unknown CE")?;
                attack = attack
                    .checked_add(curve(&data.atk_growth, read(&ce.level, 1, "CE level"))?)
                    .context("ATK overflow")?;
                let limit = read(&ce.limit_count, 0, "CE limit");
                ce_skills = fgo_constraints::equip_skills(data, limit).collect();
            }
            let skills = std::array::from_fn(|n| owned.skills[n].value().copied().unwrap_or(1));
            let appearance = m
                .appearance
                .unwrap_or_else(|| Appearance::from_progress(Some(asc)));
            let restrictions: Vec<_> = np
                .np_svts
                .iter()
                .filter(|v| v.svt_id == s.id)
                .flat_map(|v| &v.release_conditions)
                .collect();
            if !restrictions.is_empty() {
                let form = match appearance {
                    Appearance::Ascension(n) => i64::from(n),
                    Appearance::Costume(id) => i64::from(id),
                };
                if restrictions
                    .iter()
                    .all(|v| v.cond_type == "equipWithTargetCostume")
                {
                    ensure!(
                        restrictions.iter().any(|v| v.cond_num == form),
                        "selected NP unavailable in starting form"
                    );
                } else {
                    b.ev.uncertainties
                        .insert(format!("unverified NP release conditions for {}", np.id));
                }
            }
            let copy = match &m.unit {
                Unit::Owned { copy, .. } => Some(copy.clone()),
                Unit::Support { .. } => None,
            };
            let actor = Fighter {
                copy,
                original_slot: i,
                servant: s.id,
                attack,
                np: m.np,
                np_level,
                gauge: 0,
                cooldowns: [0; 3],
                buffs: vec![],
                appearance,
                skill_levels: skills,
                level,
                ascension: asc,
                reload_used: [false; 3],
            };
            b.actors[i] = Some(actor);
            for passive in &s.class_passive {
                b.passive(i, &passive.functions, 1)?;
            }
            for ce in ce_skills {
                b.passive(i, &ce.functions, 1)?;
            }
            for a in s
                .append_passive
                .iter()
                .filter(|a| matches!(a.num, 101 | 102 | 104))
            {
                let lv = assumed(
                    &owned.appends[(a.num - 100) as usize],
                    0,
                    format!("slot {} append {}", i + 1, a.num),
                    &mut b.ev,
                );
                if lv > 0 {
                    b.passive(i, &a.skill.functions, lv)?;
                }
            }
        }
        Ok(b)
    }
    fn passive(&mut self, i: usize, functions: &[NpFunction], level: u32) -> Result<()> {
        for f in functions {
            if economic(&f.func_type) {
                continue;
            }
            if f.func_target_type != "self" {
                self.ev
                    .uncertainties
                    .insert(format!("unresolved passive {}", f.func_type));
                continue;
            }
            if let Err(e) = self.effect(f, level, i, i, None) {
                self.ev
                    .uncertainties
                    .insert(format!("unresolved passive: {e}"));
            }
        }
        Ok(())
    }
    fn actor(&self, i: usize) -> Result<&Fighter> {
        self.actors[i].as_ref().context("empty party position")
    }
    fn actor_mut(&mut self, i: usize) -> Result<&mut Fighter> {
        self.actors[i].as_mut().context("empty party position")
    }
    fn skill(
        &mut self,
        i: Option<usize>,
        slot: usize,
        targets: &[fgo_domain::Target],
    ) -> Result<()> {
        let g = self.env.game;
        let (skill, lv) = if let Some(i) = i {
            let a = self.actor(i)?;
            let m = self.spec.slots[a.original_slot].as_ref().unwrap();
            let k = active_skill(&g.servants[&a.servant], m, a, slot)?;
            ensure!(a.cooldowns[slot] == 0, "servant skill cooling down");
            let field = &m.load(self.env.player).unwrap().servant.skills[slot];
            let lv = assumed(
                field,
                1,
                format!("slot {} skill {}", a.original_slot + 1, slot + 1),
                &mut self.ev,
            );
            if k.cond_quest_id != 0 {
                self.ev
                    .assumptions
                    .insert(format!("skill quest {} completed", k.cond_quest_id));
            }
            (k, lv)
        } else {
            ensure!(self.master[slot] == 0, "master skill cooling down");
            self.master_skill(slot)?
        };
        let cooldown = *skill
            .cool_down
            .get(lv.checked_sub(1).context("locked skill")? as usize)
            .context("missing cooldown")?;
        self.apply_skill(skill, lv, i, targets)?;
        if let Some(i) = i {
            let a = self.actor_mut(i)?;
            a.cooldowns[slot] = cooldown;
            if !a.reload_used[slot] {
                if let Some(buff) = a
                    .buffs
                    .iter_mut()
                    .find(|b| b.kind == "shortenSkillAfterUseSkill" && b.uses > 0)
                {
                    a.cooldowns[slot] = cooldown.saturating_sub(buff.value.try_into()?);
                    a.reload_used[slot] = true;
                    buff.uses -= 1;
                    a.buffs.retain(|b| b.uses != 0);
                }
            }
        } else {
            self.master[slot] = cooldown;
        }
        Ok(())
    }
    fn master_skill(&mut self, slot: usize) -> Result<(&'b Skill, u32)> {
        let id = self.spec.mystic_code.context("choose a Mystic Code")?;
        let field = self
            .env
            .player
            .mystic_codes
            .get(&id)
            .context("Mystic Code not owned")?;
        let lv = field
            .value()
            .copied()
            .context("Mystic Code level unknown")?;
        if matches!(field, Field::Assumed(_)) {
            self.ev
                .assumptions
                .insert(format!("Mystic Code {id} level = {lv}"));
        }
        let mc = self
            .env
            .game
            .mystic_codes
            .get(&id)
            .context("unknown Mystic Code")?;
        Ok((
            mc.skills.get(slot).context("unknown Mystic Code skill")?,
            lv,
        ))
    }
    fn apply_skill(
        &mut self,
        k: &Skill,
        lv: u32,
        owner: Option<usize>,
        targets: &[fgo_domain::Target],
    ) -> Result<()> {
        use fgo_domain::Target as T;
        let ally = targets.iter().find_map(T::ally).map(idx).transpose()?;
        let choices = k
            .script
            .get("SelectAddInfo")
            .and_then(|v| v.get((lv - 1) as usize))
            .and_then(|v| v.get("btn"))
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len);
        let mut selected = None;
        for t in targets.iter().filter(|t| t.ally().is_none()) {
            let (n, i) = match t {
                T::Ch2A => (2, 0),
                T::Ch2B => (2, 1),
                T::Ch3A => (3, 0),
                T::Ch3B => (3, 1),
                T::Ch3C => (3, 2),
                T::Left => (2, 0),
                T::Right => (2, 1),
                T::Transform => {
                    ensure!(
                        k.functions
                            .iter()
                            .any(|f| f.func_type == "transformServant"),
                        "unexpected transform"
                    );
                    continue;
                }
                _ => unreachable!(),
            };
            ensure!(
                n == choices && selected.replace(i).is_none(),
                "invalid skill choice"
            );
        }
        ensure!(choices == 0 || selected.is_some(), "skill choice required");
        if let Some(index) = selected {
            if let Some(conditions) = k.script["SelectAddInfo"][(lv - 1) as usize]["btn"]
                [usize::from(index)]["conds"]
                .as_array()
            {
                for c in conditions {
                    match c["cond"].as_str() {
                        Some("NONE") => {}
                        Some("STAR_HIGHER") => ensure!(
                            u64::from(self.stars)
                                >= c["value"].as_u64().context("missing star threshold")?,
                            "choice needs more stars"
                        ),
                        _ => bail!("unsupported choice condition"),
                    }
                }
            }
        }
        let needs_ally = k.functions.iter().any(|f| f.func_target_type == "ptOne");
        ensure!(
            targets.iter().filter(|t| t.ally().is_some()).count() == usize::from(needs_ally),
            "wrong number of ally targets"
        );
        if needs_ally && choices > 0 {
            ensure!(
                targets.first().and_then(T::ally).is_some(),
                "select the ally before the skill option"
            );
        }
        for f in &k.functions {
            if economic(&f.func_type) {
                continue;
            }
            let v = value_at(f, lv)?;
            if let Some(n) = v.select {
                if Some(n) != selected {
                    continue;
                }
            }
            if f.func_type == "hastenNpturn" {
                continue;
            } // enemy charge-bar counterpart to gainNp
            let recipients: Vec<usize> = match f.func_target_type.as_str() {
                "self" => vec![owner.context("self-targeting master skill")?],
                "ptOne" => vec![ally.context("ally target required")?],
                "ptAll" | "ptOther" => (0..3)
                    .filter(|i| {
                        self.actors[*i].is_some()
                            && (f.func_target_type != "ptOther" || Some(*i) != owner)
                    })
                    .collect(),
                "enemy" | "enemyAll"
                    if f.func_type == "addState"
                        && !f.buffs.is_empty()
                        && f.buffs
                            .iter()
                            .all(|b| matches!(b.kind.as_str(), "donotAct" | "donotSkill")) =>
                {
                    continue
                }
                t => bail!("unsupported skill target {t}"),
            };
            for target in recipients {
                self.effect(f, lv, owner.unwrap_or(target), target, selected)?;
            }
        }
        Ok(())
    }
    fn effect(
        &mut self,
        f: &NpFunction,
        level: u32,
        owner: usize,
        target: usize,
        _choice: Option<u8>,
    ) -> Result<()> {
        // These buffs do not affect an NP hit or its gauge. Enemy turns and ordinary cards
        // carry separate uncertainties even when the skill's condition can be ignored here.
        if matches!(f.func_type.as_str(), "addState" | "addStateShort")
            && matches!(f.buffs.as_slice(), [b] if matches!(b.kind.as_str(),
                "invincible" | "pierceInvincible" | "avoidance" | "avoidState" | "addMaxhp"
                | "upDefence" | "subSelfdamage" | "upStarweight" | "downStarweight"
                | "upCriticalrate" | "upCriticaldamage" | "upTolerance"
                | "downCriticalRateDamageTaken" | "downCriticalStarDamageTaken"))
        {
            return Ok(());
        }
        ensure!(
            f.functvals.is_empty()
                && f.funcquest_tvals.is_empty()
                && f.script.as_object().is_none_or(|s| s.is_empty()),
            "conditional function {}",
            f.func_type
        );
        let v = value_at(f, level)?;
        ensure!(
            v.rate.is_some_and(|n| n >= 1000) && v.act_set.is_none(),
            "probabilistic or grouped function {}",
            f.func_type
        );
        let number = || -> Result<u32> { Ok(v.value.context("missing effect value")?.try_into()?) };
        match f.func_type.as_str() {
            "gainNp" => sat_gauge(self.actor_mut(target)?, number()?.into()),
            "shortenSkill" => {
                let n = number()?;
                for cd in &mut self.actor_mut(target)?.cooldowns {
                    *cd = cd.saturating_sub(n);
                }
            }
            "gainStar" => self.stars = self.stars.saturating_add(number()?),
            "lossStar" => {
                self.stars = self
                    .stars
                    .checked_sub(number()?)
                    .context("insufficient guaranteed stars for choice")?
            }
            "gainHp" | "hastenNpturn" => {}
            "transformServant" => {
                let form = v.form.context("unknown transformed form")?;
                let actor = self.actor(owner)?;
                let data = &self.env.game.servants[&actor.servant];
                ensure!(
                    number()? == data.id,
                    "different transformed servant unsupported"
                );
                let mut ids = data.noble_phantasms.iter().filter(|n| {
                    n.np_svts.iter().any(|s| {
                        s.svt_id == data.id
                            && s.release_conditions.iter().any(|r| {
                                r.cond_type == "equipWithTargetCostume"
                                    && r.cond_num == i64::from(form)
                            })
                    })
                });
                let np = ids.next().context("form NP unavailable")?.id;
                ensure!(ids.next().is_none(), "ambiguous form NP");
                let a = self.actor_mut(owner)?;
                a.np = np;
                a.appearance = Appearance::from_progress(Some(form));
            }
            "addState" | "addStateShort" => {
                let buff = f.buffs.first().context("missing buff")?;
                ensure!(f.buffs.len() == 1, "multiple buff definitions");
                let card = match buff.ck_self_indv.as_slice() {
                    [] => None,
                    [t] => Some(
                        match t.id {
                            4001 => "1",
                            4002 => "2",
                            4003 => "3",
                            _ => bail!("unsupported buff condition {}", t.id),
                        }
                        .into(),
                    ),
                    _ => bail!("multiple buff conditions"),
                };
                let target_trait = match buff.ck_op_indv.as_slice() {
                    [] => None,
                    [t] if buff.kind == "upAtk" => Some(t.id),
                    _ => bail!("conditional enemy trait"),
                };
                match buff.kind.as_str() {
                    "upAtk"
                    | "upCommandall"
                    | "upCommandatk"
                    | "upCommandnp"
                    | "upNpdamage"
                    | "upDropnp"
                    | "regainNp"
                    | "upDamage"
                    | "regainStar"
                    | "shortenSkillAfterUseSkill" => {
                        let turns = v.turns.unwrap_or(-1);
                        let uses = v.count.unwrap_or(-1);
                        ensure!(turns == -1 || turns > 0, "invalid buff duration");
                        ensure!(uses == -1 || uses > 0, "invalid buff count");
                        self.actor_mut(target)?.buffs.push(Modifier {
                            kind: buff.kind.clone(),
                            value: v.value.context("missing buff value")?.try_into()?,
                            turns,
                            uses,
                            card,
                            target_trait,
                        });
                    }
                    k => bail!("unsupported buff {k}"),
                }
            }
            s => bail!("unsupported function {s}"),
        }
        Ok(())
    }
    fn tick(&mut self) -> Result<()> {
        self.stars = 0;
        for a in self.actors[..3].iter_mut().flatten() {
            for cd in &mut a.cooldowns {
                *cd = cd.saturating_sub(1);
            }
            let mut charge = 0;
            for b in &mut a.buffs {
                if b.kind == "regainNp" {
                    charge += u64::try_from(b.value)?;
                }
                if b.kind == "regainStar" {
                    self.stars = self.stars.saturating_add(b.value.try_into()?);
                }
                if b.turns > 0 {
                    b.turns -= 1;
                }
            }
            sat_gauge(a, charge);
            a.buffs.retain(|b| b.turns != 0 && b.uses != 0);
        }
        for cd in &mut self.master {
            *cd = cd.saturating_sub(1);
        }
        Ok(())
    }
    fn target(&self) -> Result<usize> {
        if self.enemies.get(self.enemy).is_some_and(|e| e.hp > 0) {
            Ok(self.enemy)
        } else {
            self.enemies
                .iter()
                .position(|e| e.hp > 0)
                .context("wave already cleared")
        }
    }
    fn np(&mut self, i: usize) -> Result<(WaveResult, Timing)> {
        let env = self.env;
        let a = self.actor(i)?;
        let n = env.game.servants[&a.servant]
            .noble_phantasms
            .iter()
            .find(|n| n.id == a.np)
            .context("unknown form NP")?;
        let pos = n
            .functions
            .iter()
            .position(|f| f.func_type.starts_with("damageNp"))
            .context("non-damaging NP")?;
        let level = a.np_level;
        self.actor_mut(i)?.gauge = 0;
        for f in &n.functions[..pos] {
            self.np_effect(i, f, level)?;
        }
        let single = n.functions[pos].func_target_type == "enemy";
        let target = if single {
            Some(self.enemies[self.target()?].unique_id)
        } else {
            None
        };
        let stage = Stage {
            wave: self.stage as u32 + 1,
            enemies: self.enemies.iter().filter(|e| e.hp > 0).cloned().collect(),
        };
        let a = self.actor_mut(i)?;
        let mut e = Effects::default();
        for b in a
            .buffs
            .iter_mut()
            .filter(|b| b.card.as_ref().is_none_or(|c| c == &n.card))
        {
            if let Some(t) = b.target_trait {
                let mut matched = false;
                for enemy in &stage.enemies {
                    if target.is_some_and(|id| id != enemy.unique_id) {
                        continue;
                    }
                    if enemy.traits.iter().any(|tag| tag.id == t)
                        || u32::try_from(t)
                            .ok()
                            .and_then(|t| env.game.traits.get(&t))
                            .and_then(|s| s.strip_prefix("class"))
                            .is_some_and(|s| s.eq_ignore_ascii_case(&enemy.svt.class_name))
                    {
                        let value = e.enemy_attack_up.entry(enemy.unique_id).or_default();
                        *value = value
                            .checked_add(b.value)
                            .context("conditional ATK overflow")?;
                        matched = true;
                    }
                }
                if matched && b.uses > 0 {
                    b.uses -= 1
                }
                continue;
            }
            let dst = match b.kind.as_str() {
                "upAtk" => &mut e.attack_up,
                "upCommandall" => &mut e.card_up,
                "upCommandatk" => &mut e.damage_card_up,
                "upCommandnp" => &mut e.refund_card_up,
                "upNpdamage" => &mut e.np_damage_up,
                "upDropnp" => &mut e.np_gain_up,
                "upDamage" => &mut e.flat_damage,
                _ => continue,
            };
            *dst = dst.checked_add(b.value).context("buff overflow")?;
            if b.uses > 0 {
                b.uses -= 1;
            }
        }
        a.buffs.retain(|b| b.uses != 0);
        let key = Animation {
            servant: a.servant,
            np: a.np,
            appearance: a.appearance,
        };
        let wave = resolve_np(
            env.game,
            &stage,
            &Attack {
                servant_id: a.servant,
                np_id: a.np,
                np_level: level,
                total_attack: a.attack,
                target,
                effects: e,
                defenses: Default::default(),
            },
            false,
        )?;
        sat_gauge(a, wave.refund);
        for result in &wave.enemies {
            self.enemies
                .iter_mut()
                .find(|e| e.unique_id == result.id)
                .unwrap()
                .hp = result.hp_remaining;
            self.ev.np_hits += result.hits.len();
        }
        for f in &n.functions[pos + 1..] {
            self.np_effect(i, f, level)?;
        }
        let timing = animation_time(
            key,
            n.np_distribution.len().try_into()?,
            if single {
                Targeting::Single
            } else {
                Targeting::All
            },
            env.timings,
        );
        Ok((wave, timing))
    }
    fn np_effect(&mut self, i: usize, f: &NpFunction, level: u32) -> Result<()> {
        if f.func_type == "hastenNpturn"
            || (f.func_target_type.starts_with("enemy") && self.enemies.iter().all(|e| e.hp == 0))
        {
            return Ok(());
        }
        if f.func_target_type == "self" {
            return self.effect(f, level, i, i, None);
        }
        if f.func_target_type == "ptAll" {
            for j in 0..3 {
                if self.actors[j].is_some() {
                    self.effect(f, level, i, j, None)?;
                }
            }
            return Ok(());
        }
        bail!(
            "unsupported NP effect {} on {}",
            f.func_type,
            f.func_target_type
        )
    }
    fn cards(&mut self, count: u8) -> Result<()> {
        if count == 0 || self.enemies.iter().all(|e| e.hp == 0) {
            return Ok(());
        }
        ensure!(
            self.env.face_damage > 0,
            "face-card damage assumption required"
        );
        for _ in 0..count {
            let Ok(i) = self.target() else { break };
            self.enemies[i].hp = self.enemies[i]
                .hp
                .saturating_sub(self.env.face_damage.into());
            self.ev.face_cards += 1;
            self.ms += u64::from(self.env.pacing.card_ms);
        }
        Ok(())
    }
    fn finish(self, deficit: Option<Deficit>) -> Replay {
        let cleared = deficit.is_none();
        let seconds = self.ms as f64 / 1000.;
        Replay {
            cleared,
            zero_random: cleared && self.ev.zero_random(self.env.quest.stages.len()),
            milliseconds: self.ms,
            seconds,
            runs_per_hour: (cleared && seconds > 0.).then(|| 3600. / seconds),
            evidence: self.ev,
            deficit,
            steps: self.steps,
            party: self.actors,
            master_cooldowns: self.master,
            spells_used: self.spells,
            pacing: self.env.pacing.clone(),
        }
    }
}
fn economic(k: &str) -> bool {
    matches!(
        k,
        "eventDropUp"
            | "servantFriendshipUp"
            | "qpDropUp"
            | "qpDropRateUp"
            | "friendPointUp"
            | "userEquipExpUp"
            | "userExpUp"
    )
}
pub fn replay(env: &Encounter<'_>, party: &Party, script: &Script) -> Result<Replay> {
    let mut b = Battle::new(env, party)?;
    let p = env.pacing;
    for (turn, t) in script.turns.iter().enumerate() {
        if turn > 0
            && t.wave as usize == b.stage + 2
            && script.turns[turn - 1].wave as usize == b.stage + 1
        {
            let remaining = b
                .enemies
                .iter()
                .try_fold(0u64, |sum, e| sum.checked_add(e.hp))
                .context("enemy HP sum overflow")?;
            return Ok(b.finish(Some(Deficit::EnemyHp { remaining })));
        }
        ensure!(
            b.stage < env.quest.stages.len() && t.wave as usize == b.stage + 1,
            "script wave does not match living enemies"
        );
        b.ms += u64::from(p.turn_ms);
        if turn == 0 || script.turns[turn - 1].wave != t.wave {
            b.ms += u64::from(p.wave_ms);
        }
        let mut cards = 0;
        let mut attacks = false;
        let mut nps = BTreeSet::new();
        let mut selected_gauges = [0u64; 3];
        for a in &t.actions {
            let start = b.ms;
            let mut result = None;
            let mut anim = None;
            let wave_already_cleared = b.enemies.iter().all(|e| e.hp == 0);
            if attacks {
                ensure!(
                    matches!(a, Np { .. } | FaceCards { .. } | NoOp),
                    "preparation after attack selection"
                );
            }
            if !attacks && matches!(a, Np { .. } | CardsBefore { .. } | FaceCards { .. }) {
                selected_gauges =
                    std::array::from_fn(|i| b.actors[i].as_ref().map_or(0, |actor| actor.gauge));
            }
            match a {
                Action::Skill {
                    seat,
                    skill,
                    targets,
                } => {
                    b.skill(Some(idx(*seat)?), idx(*skill)?, targets)?;
                    b.ms += u64::from(p.skill_ms) + targets.len() as u64 * u64::from(p.target_ms);
                }
                Master { skill, target } => {
                    b.skill(None, idx(*skill)?, target.as_slice())?;
                    b.ms += u64::from(p.skill_ms)
                        + u64::from(target.is_some()) * u64::from(p.target_ms);
                }
                Swap { front, back } => {
                    let f = idx(*front)?;
                    let r = idx(*back)? + 3;
                    b.actor(f)?;
                    b.actor(r)?;
                    let (k, lv) = b.master_skill(2)?;
                    ensure!(
                        b.master[2] == 0
                            && k.functions.iter().any(|f| f.func_type == "replaceMember"),
                        "Order Change unavailable"
                    );
                    b.master[2] = *k
                        .cool_down
                        .get(lv.checked_sub(1).context("invalid Mystic Code level")? as usize)
                        .context("missing Order Change cooldown")?;
                    b.actors.swap(f, r);
                    b.ms += u64::from(p.swap_ms);
                }
                Spell { seat } => {
                    ensure!(b.spells < 3, "no remaining command spell");
                    sat_gauge(b.actor_mut(idx(*seat)?)?, 10000);
                    b.spells += 1;
                    b.ms += u64::from(p.spell_ms);
                }
                Action::Target { enemy } => {
                    let i = idx(*enemy)?;
                    ensure!(
                        b.enemies.get(i).is_some_and(|e| e.hp > 0),
                        "invalid enemy target"
                    );
                    b.enemy = i;
                    b.ms += u64::from(p.target_ms);
                }
                CardsBefore { count } | FaceCards { count } => {
                    ensure!(
                        *count
                            <= if matches!(a, CardsBefore { .. }) {
                                2
                            } else {
                                3
                            },
                        "invalid card count"
                    );
                    cards += u32::from(*count);
                    ensure!(cards <= 3, "more than three cards");
                    b.cards(*count)?;
                    attacks = true;
                }
                Np { seat } => {
                    attacks = true;
                    cards += 1;
                    ensure!(cards <= 3, "more than three cards");
                    let i = idx(*seat)?;
                    b.actor(i)?;
                    let gauge = selected_gauges[i];
                    if gauge < 10000 {
                        return Ok(b.finish(Some(Deficit::Gauge {
                            seat: *seat,
                            missing: 10000 - gauge,
                        })));
                    }
                    ensure!(nps.insert(i), "same NP card selected twice in one turn");
                    if !wave_already_cleared {
                        if nps.len() > 1 || b.actor(i)?.gauge >= 20000 {
                            b.ev.uncertainties
                                .insert("NP overcharge uses OC1 effect values".into());
                        }
                        let (res, time) = b.np(i)?;
                        b.ms += u64::from(time.milliseconds);
                        result = Some(res);
                        anim = Some(time);
                    }
                }
                NoOp => {}
            }
            b.steps.push(Step {
                turn: turn + 1,
                wave: t.wave,
                action: a.clone(),
                skipped: wave_already_cleared,
                milliseconds: b.ms - start,
                np: result,
                animation: anim,
                front_gauges: std::array::from_fn(|i| b.actors[i].as_ref().map(|a| a.gauge)),
            });
        }
        if b.enemies.iter().all(|e| e.hp == 0) {
            b.stage += 1;
            b.ev.waves_cleared = b.stage;
            if let Some(s) = env.quest.stages.get(b.stage) {
                b.enemies = s.enemies.clone();
                b.enemy = 0;
            }
        } else if turn + 1 < script.turns.len() {
            b.ev.uncertainties
                .insert("enemy action and unselected cards between turns".into());
        }
        b.tick()?;
    }
    let deficit = if b.stage == env.quest.stages.len() {
        None
    } else if script
        .turns
        .last()
        .is_some_and(|t| t.wave as usize == b.stage + 1)
    {
        Some(Deficit::EnemyHp {
            remaining: b.enemies.iter().map(|e| e.hp).sum(),
        })
    } else {
        Some(Deficit::Waves {
            remaining: env.quest.stages.len() - b.stage,
        })
    };
    Ok(b.finish(deficit))
}
