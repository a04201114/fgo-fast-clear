#[path = "cases/planning_boundaries.rs"]
mod boundaries;
#[path = "support/planner.rs"]
mod fixture;
use fgo_application::*;
use fgo_constraints::Mode;
use fgo_domain::*;
use fgo_simulator::{replay, Deficit, Encounter};
use fgo_solver::search;
use fgo_storage::Store;
use fixture::*;
use std::collections::BTreeMap;

struct World {
    g: GameData,
    p: PlayerSnapshot,
    q: QuestSnapshot,
    t: BTreeMap<Animation, u32>,
    pacing: Pacing,
    face: u32,
}
impl World {
    fn new() -> Self {
        let mut app = Backend {
            store: Store::memory().unwrap(),
        };
        seed(&mut app);
        Self {
            g: app.data(Region::NA).unwrap(),
            p: app.store.player(Region::NA, "planner").unwrap().unwrap(),
            q: app.phase(&Source, Region::NA, 9001, 1).unwrap(),
            t: Default::default(),
            pacing: Default::default(),
            face: 0,
        }
    }
    fn env(&self) -> Encounter<'_> {
        Encounter {
            game: &self.g,
            player: &self.p,
            quest: &self.q,
            timings: &self.t,
            pacing: &self.pacing,
            face_damage: self.face,
        }
    }
    fn wave(&mut self, hp: u64) {
        self.q.stages.truncate(1);
        for e in &mut self.q.stages[0].enemies {
            e.hp = hp;
        }
    }
}
fn cmd(s: &str) -> Script {
    parse_autoskill(s).unwrap()
}
fn rule() -> Rules {
    Rules::default()
}
fn public_world() -> World {
    let mut w = World::new();
    w.wave(1);
    let public: Vec<Servant> = serde_json::from_slice(include_bytes!(
        "../../../fixtures/planner/public-servants.json"
    ))
    .unwrap();
    w.g.servants.extend(public.into_iter().map(|s| (s.id, s)));
    let ces: Vec<Equip> = serde_json::from_slice(include_bytes!(
        "../../../fixtures/planner/public-equips.json"
    ))
    .unwrap();
    w.g.equips.extend(ces.into_iter().map(|s| (s.id, s)));
    w.g.constants.class_relation = serde_json::from_slice(include_bytes!(
        "../../../fixtures/atlas/farmers/NiceClassRelation.json"
    ))
    .unwrap();
    w.g.constants.class_attack = serde_json::from_slice(include_bytes!(
        "../../../fixtures/atlas/farmers/NiceClassAttackRate.json"
    ))
    .unwrap();
    w.g.constants.attribute_relation = serde_json::from_slice(include_bytes!(
        "../../../fixtures/atlas/farmers/NiceAttributeRelation.json"
    ))
    .unwrap();
    w
}
#[test]
fn actual_atlas_order_change_form_choice_and_support_ce_rates() {
    let mut w = public_world();
    let mut p = Party::default();
    let s = w.p.servants.get_mut("s1").unwrap();
    s.card.id = 304800;
    s.card.limit_count = Field::Actual(4);
    s.card.level = Field::Actual(80);
    s.skills[2] = Field::Actual(10);
    let mut m = member(1);
    m.appearance = Some(Appearance::Ascension(1));
    m.np = 304801;
    m.unit = Unit::Owned {
        copy: "s1".into(),
        ce: None,
    };
    p.slots[0] = Some(m);
    let r = replay(&w.env(), &p, &cmd("cM")).unwrap();
    let a = r.party[0].as_ref().unwrap();
    assert_eq!(a.np, 304802);
    assert_eq!(a.appearance, Appearance::Ascension(3));
    assert_eq!(a.gauge, 10000);
    p.slots[0].as_mut().unwrap().np = 304802;
    assert!(replay(&w.env(), &p, &cmd("4")).is_err());
    let s = w.p.servants.get_mut("s1").unwrap();
    s.card.id = 2501100;
    p.slots[0].as_mut().unwrap().np = 2501101;
    assert!(replay(&w.env(), &p, &cmd("a[Ch2A]")).is_ok());
    assert!(replay(&w.env(), &p, &cmd("a[Ch2B]")).is_err());
    let bella =
        w.g.equips
            .values()
            .find(|e| e.name == "Bella Lisa")
            .unwrap()
            .id;
    let mut ce = w.p.equips["e1"].clone();
    ce.id = bella;
    p.slots[0].as_mut().unwrap().unit = Unit::Support {
        servant: Box::new(w.p.servants["s1"].clone()),
        ce: Some(ce),
    };
    let report = fgo_constraints::check(&w.g, &w.p, &p, &rule()).unwrap();
    assert_eq!(report.bonuses.qp_per_mille, 150);
}
#[test]
fn public_jeanne_and_kaleidoscope_report_actual_animation_and_per_hit_refund() {
    let mut w = public_world();
    let a = w.p.servants.get_mut("s1").unwrap();
    a.card.id = 203200;
    a.card.limit_count = Field::Actual(4);
    a.card.level = Field::Actual(80);
    w.p.equips.get_mut("e1").unwrap().id = 9400340;
    let mut p = Party::default();
    let mut m = member(1);
    m.np = 203201;
    p.slots[0] = Some(m);
    let r = replay(&w.env(), &p, &cmd("4")).unwrap();
    assert!(r.cleared);
    let t = r.steps[0].animation.unwrap();
    assert_eq!(t.source, TimingSource::PublishedMedian);
    assert_eq!(t.milliseconds, 12700);
    assert!(r.steps[0].np.as_ref().unwrap().refund > 0);
    assert_eq!(r.steps[0].np.as_ref().unwrap().enemies.len(), 3);
}
#[test]
fn generates_a_clear_from_box_with_no_supplied_party_or_command() {
    let mut w = World::new();
    w.wave(100);
    let req = Search {
        max_turns: 1,
        team_size: 1,
        copies: Some(["s1".into()].into()),
        max_parties: 12,
        prep_per_turn: 0,
        ..Default::default()
    };
    let out = fgo_solver::solve(&w.env(), &req, &rule()).unwrap();
    assert!(!out.plans.is_empty());
    assert_eq!(out.plans[0].script, cmd("4"));
    assert!(!out.stats.budget_reached);
}
#[test]
fn three_and_four_wave_minimum_roll_evidence_and_timing() {
    let mut w = World::new();
    let p = party();
    let r = replay(&w.env(), &p, &script()).unwrap();
    assert!(r.cleared && r.zero_random);
    assert_eq!(r.evidence.np_hits, 27);
    assert_eq!(r.evidence.minimum_roll_per_mille, 900);
    assert!(r.steps.iter().all(|s| s
        .np
        .as_ref()
        .unwrap()
        .enemies
        .iter()
        .all(|e| e.hits.len() == 3 && e.hits.last().unwrap().overkill)));
    assert_eq!(r.runs_per_hour.unwrap(), 3600. / r.seconds);
    w.t.insert(
        Animation {
            servant: 101,
            np: 1011,
            appearance: Appearance::Ascension(1),
        },
        100,
    );
    let after = replay(&w.env(), &p, &script()).unwrap();
    assert!(after.milliseconds < r.milliseconds);
    assert_eq!(
        after.steps[0].animation.unwrap().source,
        TimingSource::UserOverride
    );
    let mut s = w.q.stages[0].clone();
    s.wave = 4;
    w.q.stages.push(s);
    assert!(
        replay(&w.env(), &p, &cmd("4,#,5,#,6,#,x114"))
            .unwrap()
            .cleared
    );
}
#[test]
fn swap_carries_charge_cooldowns_and_buffs_and_freezes_reserve() {
    let mut w = World::new();
    let p = party();
    let plan = cmd("ab(1[Ch2A])x114,#,5,#,6");
    let r = replay(&w.env(), &p, &plan).unwrap();
    assert!(r.cleared);
    let rear = r.party[3].as_ref().unwrap();
    assert_eq!(rear.servant, 101);
    assert_eq!(rear.cooldowns, [2, 3, 0]);
    assert_eq!(rear.buffs[0].turns, 2);
    assert_eq!(r.party[0].as_ref().unwrap().servant, 104);
    assert!(replay(&w.env(), &p, &cmd("aax114")).is_err());
    assert!(replay(&w.env(), &p, &cmd("x11x11")).is_err());
    let mut wave = w.q.stages[0].clone();
    wave.wave = 4;
    w.q.stages.push(wave);
    let after = replay(&w.env(), &p, &cmd("ab(1[Ch2A])x114,#,5,#,6,#,x114")).unwrap();
    assert_eq!(after.party[0].as_ref().unwrap().cooldowns[0], 1);
}
#[test]
fn choices_target_and_effect_order_are_observable() {
    let mut w = World::new();
    w.wave(10);
    let mut p = party();
    if let Unit::Owned { ce, .. } = &mut p.slots[0].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    let a = replay(&w.env(), &p, &cmd("c[Ch3A]4")).unwrap();
    assert_eq!(
        a.deficit,
        Some(Deficit::Gauge {
            seat: 1,
            missing: 1000
        })
    );
    assert!(replay(&w.env(), &p, &cmd("c[Ch3B]4")).unwrap().cleared);
    assert!(replay(&w.env(), &p, &cmd("b(1[Ch2B])4")).unwrap().cleared);
    assert!(replay(&w.env(), &p, &cmd("b(2[Ch2B])4"))
        .unwrap()
        .deficit
        .is_some());
    assert!(replay(&w.env(), &p, &cmd("b(1[Ch3C])4")).is_err());
    assert!(replay(&w.env(), &p, &cmd("6a")).is_err());
    assert!(replay(&w.env(), &p, &cmd("k1a4")).unwrap().cleared);
}
#[test]
fn repeated_turns_preserve_hp_and_expire_effects() {
    let mut w = World::new();
    w.wave(450);
    let p = party();
    let r = replay(&w.env(), &p, &cmd("b(2[Ch2A])4,5")).unwrap();
    assert!(r.cleared && !r.zero_random);
    assert!(r.party[1].as_ref().unwrap().buffs.is_empty());
    assert!(!r.evidence.uncertainties.is_empty());
    let first = r.steps[1].np.as_ref().unwrap().enemies[0].hp_remaining;
    assert_eq!(
        r.steps[2].np.as_ref().unwrap().enemies[0].hits[0].hp_before,
        first
    );
    assert!(replay(&w.env(), &p, &cmd("t34")).is_ok());
    assert!(replay(
        &w.env(),
        &p,
        &Script {
            turns: vec![Turn {
                wave: 1,
                actions: vec![Action::Target { enemy: 4 }]
            }]
        }
    )
    .is_err());
}
#[test]
fn constraints_check_distinct_event_bond_qp_cost_friend_and_rear() {
    let w = World::new();
    let mut p = party();
    let friend = w.p.servants["s6"].clone();
    let ce = w.p.equips["e6"].clone();
    p.slots[5].as_mut().unwrap().unit = Unit::Support {
        servant: Box::new(friend),
        ce: Some(ce),
    };
    let mut r = Rules {
        event_slots: 6,
        event_id: Some(44),
        max_cost: Some(55),
        bond_per_mille: 400,
        qp_per_mille: 400,
        support_servant: Some(106),
        support_ce: Some(900),
        support_mlb: true,
        rear: BTreeMap::from([(1, "s4".into()), (2, "s5".into())]),
        ..rule()
    };
    let c = fgo_constraints::check(&w.g, &w.p, &p, &r).unwrap();
    assert!(c.violations.is_empty(), "{:?}", c.violations);
    assert_eq!(c.bonuses.cost, Some(55));
    assert_eq!(c.bonuses.event_drop, 12);
    assert_eq!(c.bonuses.bond_per_mille, 400);
    r.max_cost = Some(54);
    r.rear.insert(3, "s6".into());
    r.support_ce = Some(999);
    assert!(
        fgo_constraints::check(&w.g, &w.p, &p, &r)
            .unwrap()
            .violations
            .len()
            >= 3
    );
    let r = Rules {
        event_slots: 4,
        event_ces: [900].into(),
        ban_swap: true,
        ..rule()
    };
    assert!(fgo_constraints::check(&w.g, &w.p, &party(), &r)
        .unwrap()
        .violations
        .is_empty());
    assert!(!fgo_constraints::allows(&r, &cmd("x31o1")));
    assert!(fgo_constraints::allows(
        &Rules {
            command_spells: 1,
            ..rule()
        },
        &cmd("o2")
    ));
    assert!(!fgo_constraints::allows(&r, &cmd("n1")));
}
#[test]
fn face_cards_and_missing_training_are_identified() {
    let mut w = World::new();
    w.wave(100);
    w.q.stages[0].enemies[2].hp = 250;
    w.face = 50;
    let mut s = cmd("4");
    s.turns[0].actions.push(Action::FaceCards { count: 1 });
    let mut p = party();
    p.slots[5] = None;
    let out = replay(&w.env(), &p, &s).unwrap();
    assert!(out.cleared && !out.zero_random);
    assert_eq!(out.evidence.face_cards, 1);
    assert!(!fgo_solver::accepted(&out, &rule()));
    assert!(fgo_solver::accepted(
        &out,
        &Rules {
            mode: Mode::FaceCards,
            ..rule()
        }
    ));
    w.wave(100);
    w.p.servants.get_mut("s1").unwrap().card.level = Field::Missing;
    let r = replay(&w.env(), &p, &cmd("4")).unwrap();
    assert!(r.cleared && !r.zero_random);
    assert!(r
        .evidence
        .assumptions
        .iter()
        .any(|x| x.contains("level = 1")));
}
#[test]
fn rayon_matches_exhaustive_and_pruning_keeps_reasons() {
    let mut w = World::new();
    w.wave(100);
    w.g.servants.get_mut(&101).unwrap().skills.clear();
    let mut good = Party::default();
    good.slots[0] = Some(member(1));
    let mut bad = good.clone();
    if let Unit::Owned { ce, .. } = &mut bad.slots[0].as_mut().unwrap().unit {
        *ce = None;
    }
    let mut dupe = good.clone();
    dupe.slots[1] = good.slots[0].clone();
    let req = Search {
        parties: vec![bad, dupe, good],
        scripts: vec![cmd("t24"), cmd("4")],
        max_turns: 1,
        top: 10,
        ..Default::default()
    };
    let serial = search(&w.env(), &req, &rule(), false, false).unwrap();
    let parallel = search(&w.env(), &req, &rule(), true, true).unwrap();
    let keys = |s: &Results| {
        s.plans
            .iter()
            .map(|p| (p.script.clone(), p.replay.milliseconds))
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&serial), keys(&parallel));
    assert_eq!(parallel.stats.np_pruned, 1);
    assert_eq!(parallel.stats.skeleton_pruned, 1);
    assert_eq!(parallel.plans.len(), 1);
    assert_eq!(
        parallel.plans[0].deleted[0].action,
        Action::Target { enemy: 2 }
    );
    assert!(!parallel.plans[0].deleted[0].reason.is_empty());
    let req = Search {
        scripts: vec![],
        prep_per_turn: 0,
        ..req
    };
    let a = search(&w.env(), &req, &rule(), false, false).unwrap();
    let b = search(&w.env(), &req, &rule(), true, true).unwrap();
    assert_eq!(keys(&a), keys(&b));
}
#[test]
fn compares_exact_five_and_six_and_stable_top_n() {
    let w = World::new();
    let a = party();
    let mut b = a.clone();
    if let Unit::Owned { ce, .. } = &mut b.slots[5].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    let q = Search {
        parties: vec![b, a],
        scripts: vec![script()],
        ..Default::default()
    };
    let r = Rules {
        event_id: Some(44),
        ..rule()
    };
    let compare = fgo_solver::compare(&w.env(), &q, &r).unwrap();
    assert_eq!(compare.five.unwrap().bonuses.event_slots, 5);
    assert_eq!(compare.six.unwrap().bonuses.event_slots, 6);
    assert_eq!(compare.five_minus_six_seconds, Some(0.));
    let out = search(&w.env(), &q, &r, true, true).unwrap();
    assert_eq!(out.plans[0].bonuses.event_slots, 6);
}
#[test]
fn advisor_replays_and_prices_minimal_active_and_append_alternatives() {
    let mut w = World::new();
    w.wave(100);
    let mut p = party();
    for s in &mut p.slots[1..] {
        *s = None
    }
    if let Unit::Owned { ce, .. } = &mut p.slots[0].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    let script = cmd("a4");
    let deficit = replay(&w.env(), &p, &script).unwrap().deficit.unwrap();
    let near = Near {
        party: p,
        script,
        deficit,
    };
    let mut free = w.q.clone();
    free.quest.kind = "free".into();
    free.quest.after_clear = "repeatLast".into();
    free.quest.closed_at = i64::MAX;
    free.quest.id = 9100;
    free.quest.war_id = 500;
    w.g.wars.get_mut(&500).unwrap().event_id = 0;
    let r = fgo_advisor::advise(
        &w.env(),
        &near,
        &rule(),
        &AdvisorOptions {
            max_dimensions: 1,
            ..Default::default()
        },
        &[free],
    )
    .unwrap();
    assert_eq!(r.options.len(), 2);
    let active = &r.options[0];
    assert_eq!(active.upgrades[0].kind, fgo_advisor::Kind::Active(1));
    assert_eq!(active.upgrades[0].to, 2);
    assert_eq!(active.cost.qp, 10000);
    assert_eq!(active.inventory.qp.remaining, Some(40000));
    assert_eq!(active.inventory.materials[&6001].missing, Some(2));
    assert_eq!(active.farms[&6001][0].quest, 9100);
    assert!(active.farms[&6001][0].source.ends_with("/NA/quest/9100/1"));
    assert!(r.options.iter().all(|x| x.replay.cleared));
    assert_eq!(
        r.options[1].inventory.servant_coins[&101].missing,
        Some(120)
    );
    assert_eq!(w.p.coins[&101], Field::UserSpecified(0));
    assert_eq!(w.p.servants["s1"].skills[0].value(), Some(&1));
}
#[test]
fn advisor_distinguishes_lore_known_zero_and_unknown_stock() {
    let mut w = World::new();
    w.wave(10);
    w.p.servants.get_mut("s1").unwrap().skills[0] = Field::Actual(9);
    let mut p = Party::default();
    p.slots[0] = Some(member(1));
    if let Unit::Owned { ce, .. } = &mut p.slots[0].as_mut().unwrap().unit {
        *ce = None;
    }
    w.p.coins.remove(&101);
    let script = cmd("a4");
    let near = Near {
        deficit: replay(&w.env(), &p, &script).unwrap().deficit.unwrap(),
        party: p,
        script,
    };
    let r = fgo_advisor::advise(
        &w.env(),
        &near,
        &rule(),
        &AdvisorOptions {
            max_dimensions: 1,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    assert_eq!(r.options[0].cost.lores, 0);
    assert_eq!(r.options[0].inventory.servant_coins[&101].missing, None);
    let lore = r.options.iter().find(|a| a.cost.lores == 1).unwrap();
    assert_eq!(lore.inventory.lores.missing, Some(1));
    assert_eq!(lore.cost.qp, 90000);
}
#[test]
fn advisor_validates_level_ascension_and_grail_prerequisites() {
    let mut w = World::new();
    w.wave(220);
    let mut p = Party::default();
    p.slots[0] = Some(member(1));
    let make = |w: &World, damage: u64| {
        let mut q = w.q.clone();
        for e in &mut q.stages[0].enemies {
            e.hp = damage
        }
        let e = Encounter {
            quest: &q,
            ..w.env()
        };
        let s = cmd("4");
        let n = Near {
            party: p.clone(),
            deficit: replay(&e, &p, &s).unwrap().deficit.unwrap(),
            script: s,
        };
        fgo_advisor::advise(
            &e,
            &n,
            &rule(),
            &AdvisorOptions {
                max_dimensions: 2,
                ..Default::default()
            },
            &[],
        )
        .unwrap()
    };
    let r = make(&w, 220);
    let a = r
        .options
        .iter()
        .find(|a| {
            a.upgrades
                .iter()
                .any(|u| u.kind == fgo_advisor::Kind::Ascension)
        })
        .unwrap();
    assert!(a
        .upgrades
        .iter()
        .any(|u| u.kind == fgo_advisor::Kind::Level));
    assert_eq!(a.cost.all_class_five_star_embers, 1);
    assert_eq!(a.cost.qp, 5200);
    let s = w.p.servants.get_mut("s1").unwrap();
    s.card.limit_count = Field::Actual(4);
    s.card.level = Field::Actual(5);
    let r = make(&w, 310);
    let a = r.options.iter().find(|a| a.cost.grails == 1).unwrap();
    assert!(a.replay.cleared);
    assert_eq!(a.inventory.grails.owned, None);
    assert_eq!(a.cost.qp, 1000440);
}
