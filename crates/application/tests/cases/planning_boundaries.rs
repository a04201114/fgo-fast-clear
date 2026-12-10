use super::*;

#[test]
fn cancelled_and_expired_searches_stop_before_replay() {
    use std::{
        sync::{atomic::AtomicBool, Arc},
        time::Duration,
    };
    let w = World::new();
    for (cancelled, timeout, message) in [
        (true, Duration::from_secs(5), "cancelled"),
        (false, Duration::ZERO, "timed out"),
    ] {
        let req = Search {
            control: SearchControl::timed(Arc::new(AtomicBool::new(cancelled)), timeout),
            ..Default::default()
        };
        let err = fgo_solver::solve(&w.env(), &req, &Rules::default())
            .err()
            .unwrap();
        assert!(err.to_string().contains(message));
    }
}

#[test]
fn selection_checks_charge_before_the_first_np_and_rejects_repeat_cards() {
    let mut w = World::new();
    w.wave(300);
    let f:NpFunction=serde_json::from_value(serde_json::json!({"funcType":"gainNp","funcTargetType":"ptAll","svals":[{"Rate":1000,"Value":10000}]})).unwrap();
    w.g.servants.get_mut(&101).unwrap().noble_phantasms[0]
        .functions
        .push(f);
    let mut p = party();
    if let Unit::Owned { ce, .. } = &mut p.slots[1].as_mut().unwrap().unit {
        *ce = None;
    }
    assert_eq!(
        replay(&w.env(), &p, &cmd("45")).unwrap().deficit,
        Some(Deficit::Gauge {
            seat: 2,
            missing: 10000
        })
    );
    assert!(replay(&w.env(), &p, &cmd("44")).is_err());
    let nr = replay(&w.env(), &p, &cmd("4,#,5")).unwrap();
    assert!(matches!(nr.deficit, Some(Deficit::EnemyHp { .. })));
}

#[test]
fn cleared_wave_skips_remaining_cards_and_charged_oc_has_a_warning() {
    let mut w = World::new();
    w.wave(10);
    let p = party();
    let one = replay(&w.env(), &p, &cmd("4")).unwrap();
    let chain = replay(&w.env(), &p, &cmd("45")).unwrap();
    assert!(chain.zero_random && chain.steps[1].skipped);
    assert_eq!(chain.milliseconds, one.milliseconds);
    assert_eq!(chain.party[1].as_ref().unwrap().gauge, 10000);
    w.p.servants.get_mut("s1").unwrap().np_level = Field::Actual(2);
    let np = &mut w.g.servants.get_mut(&101).unwrap().noble_phantasms[0];
    for f in &mut np.functions {
        if f.svals.len() == 1 {
            f.svals.push(f.svals[0].clone());
        }
    }
    if np.np_gain.np.len() == 1 {
        np.np_gain.np.push(np.np_gain.np[0]);
    }
    let charge:NpFunction=serde_json::from_value(serde_json::json!({"funcType":"gainNp","funcTargetType":"self","svals":[{"Rate":1000,"Value":10000}]})).unwrap();
    let skill = &mut w.g.servants.get_mut(&101).unwrap().skills[0];
    skill.functions = vec![charge];
    let over = replay(&w.env(), &p, &cmd("a4")).unwrap();
    assert!(over.cleared && !over.zero_random);
    assert!(over
        .evidence
        .uncertainties
        .iter()
        .any(|s| s.contains("overcharge")));
}
#[test]
fn target_class_append_and_skill_reload_are_copy_specific() {
    let mut w = World::new();
    w.wave(10);
    w.q.stages[0].enemies[1].traits.clear();
    let s = w.g.servants.get_mut(&101).unwrap();
    for (num, kind, val) in [(102, "upAtk", 200), (104, "shortenSkillAfterUseSkill", 1)] {
        let tags = if num == 102 {
            vec![serde_json::json!({"id":1002})]
        } else {
            vec![]
        };
        let dur =
            serde_json::json!({"Turn":-1,"Count":if num==102{-1}else{1},"Rate":1000,"Value":val});
        s.append_passive.push(serde_json::from_value(serde_json::json!({"num":num,"skill":{"functions":[{"funcType":"addState","funcTargetType":"self","buffs":[{"type":kind,"ckOpIndv":tags}],"svals":[dur]}]}})).unwrap());
    }
    w.p.servants.get_mut("s1").unwrap().appends[2] = Field::Actual(1);
    w.p.servants.get_mut("s1").unwrap().appends[4] = Field::Actual(1);
    let out = replay(&w.env(), &party(), &cmd("a4")).unwrap();
    let np = out.steps[1].np.as_ref().unwrap();
    assert!(
        np.enemies[0].total_damage > np.enemies[1].total_damage,
        "damage {:?}, actor {:?}, evidence {:?}",
        np.enemies
            .iter()
            .map(|e| e.total_damage)
            .collect::<Vec<_>>(),
        out.party[0],
        out.evidence
    );
    assert_eq!(out.party[0].as_ref().unwrap().cooldowns[0], 0);
    assert!(out.party[0].as_ref().unwrap().reload_used[0]);
}
#[test]
fn actual_domus_sample_matches_regional_permanent_free_quest_and_inventory() {
    let mut w = World::new();
    w.wave(10);
    let mut p = Party::default();
    p.slots[0] = Some(member(1));
    if let Unit::Owned { ce, .. } = &mut p.slots[0].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    let mut q = w.q.quest.clone();
    q.id = 93000301;
    q.consume = 12;
    q.kind = "free".into();
    q.after_clear = "repeatLast".into();
    q.closed_at = i64::MAX;
    let war = w.g.wars.get_mut(&q.war_id).unwrap();
    war.event_id = 0;
    war.spots[0].quests.push(q);
    let mats = &mut w
        .g
        .servants
        .get_mut(&101)
        .unwrap()
        .training
        .skill_materials
        .get_mut(&1)
        .unwrap()
        .items;
    mats[0].item.id = 6503;
    w.p.items.insert(6503, Field::Actual(0));
    let script = cmd("a4");
    let n = Near {
        party: p.clone(),
        deficit: replay(&w.env(), &p, &script).unwrap().deficit.unwrap(),
        script,
    };
    let result = fgo_advisor::advise(
        &w.env(),
        &n,
        &rule(),
        &AdvisorOptions {
            max_dimensions: 1,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    let f = &result.options[0].farms[&6503][0];
    assert_eq!(f.quest, 93000301);
    assert_eq!(f.source_region, Region::JP);
    assert_eq!(f.runs, Some(2311));
    assert_eq!(f.items_per_ap_numerator, "107");
    assert_eq!(f.items_per_ap_denominator, "2000");
    assert!(f.source.contains("02058fc7"));
    assert!(f.quest_url.contains("/NA/"));
}
#[test]
fn bounded_cartesian_reference_agrees_at_one_two_and_four_threads() {
    let mut w = World::new();
    w.wave(100);
    let mut slots: [Vec<Option<Member>>; 6] = std::array::from_fn(|_| vec![None]);
    slots[0] = vec![Some(member(2)), Some(member(1))];
    slots[1] = vec![None, Some(member(3))];
    let req = Search {
        positions: Some(slots),
        max_turns: 1,
        prep_per_turn: 0,
        ..Default::default()
    };
    let oracle = search(&w.env(), &req, &rule(), false, false).unwrap();
    let keys = |out: &Results| {
        out.plans
            .iter()
            .map(|p| {
                (
                    serde_json::to_string(&p.party).unwrap(),
                    p.script.clone(),
                    p.replay.milliseconds,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(oracle.stats.parties, 4);
    assert_eq!(oracle.plans.len(), 6);
    for n in [1, 2, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        let parallel = pool
            .install(|| search(&w.env(), &req, &rule(), true, true))
            .unwrap();
        assert_eq!(keys(&parallel), keys(&oracle));
        assert!(!parallel.stats.budget_reached);
    }
}

#[test]
fn optimistic_refund_prune_agrees_with_full_three_wave_replay() {
    let mut w = World::new();
    w.g.servants.get_mut(&101).unwrap().skills.clear();
    let mut p = Party::default();
    p.slots[0] = Some(member(1));
    let script = cmd("4,#,4,#,4");
    let req = Search {
        parties: vec![p],
        scripts: vec![script],
        ..Default::default()
    };
    let oracle = search(&w.env(), &req, &rule(), false, false).unwrap();
    let pruned = search(&w.env(), &req, &rule(), true, true).unwrap();
    assert_eq!(pruned.stats.np_pruned, 1);
    assert!(oracle.plans.is_empty() && pruned.plans.is_empty());
    assert!(matches!(oracle.near[0].deficit, Deficit::Gauge { .. }));
    assert_eq!(pruned.near[0].deficit, oracle.near[0].deficit);
}

#[test]
fn five_and_six_use_each_np_timing_and_filter_before_the_team_limit() {
    let mut w = World::new();
    w.wave(100);
    let mut six = party();
    for member in six.slots.iter_mut().flatten() {
        member.appearance = Some(Appearance::Ascension(1));
    }
    let mut five = six.clone();
    five.slots.swap(0, 3);
    if let Unit::Owned { ce, .. } = &mut five.slots[5].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    for (id, ms) in [(101, 10000), (104, 3000)] {
        w.t.insert(
            Animation {
                servant: id,
                np: id * 10 + 1,
                appearance: Appearance::Ascension(1),
            },
            ms,
        );
    }
    let rule = Rules {
        event_id: Some(44),
        ..Default::default()
    };
    let req = Search {
        parties: vec![five, six],
        scripts: vec![cmd("4")],
        max_parties: 1,
        ..Default::default()
    };
    let result = fgo_solver::compare(&w.env(), &req, &rule).unwrap();
    for (row, seconds) in [(result.five.unwrap(), 16.8), (result.six.unwrap(), 23.8)] {
        assert_eq!(row.replay.seconds, seconds);
        assert!((row.replay.runs_per_hour.unwrap() - 3600.0 / seconds).abs() < 1e-9);
    }
    assert_eq!(result.five_minus_six_seconds, Some(-7.0));
    assert!(result.five_minus_six_runs_per_hour.unwrap() > 63.0);
    assert!(!result.budget_reached);
}

#[test]
fn automatic_event_skeletons_fill_six_positions_and_report_node_cutoffs() {
    let mut w = World::new();
    w.wave(100);
    let r = Rules {
        event_slots: 6,
        event_id: Some(44),
        ..Default::default()
    };
    let mut req = Search {
        scripts: vec![cmd("4")],
        max_parties: 1,
        ..Default::default()
    };
    let found = fgo_solver::solve(&w.env(), &req, &r).unwrap();
    assert_eq!(found.plans[0].bonuses.event_slots, 6);
    req.skeleton_nodes = 1;
    let limited = fgo_solver::solve(&w.env(), &req, &r).unwrap();
    assert!(limited.plans.is_empty() && limited.stats.budget_reached);
}

#[test]
fn public_winter_crystal_jeanne_fuyuki_near_clear_prices_skill_level_four() {
    let mut w = public_world();
    let phase: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../fixtures/atlas/NA/quest-93000001-3.json"
    ))
    .unwrap();
    w.q.quest = serde_json::from_value(phase.clone()).unwrap();
    w.q.stages = serde_json::from_value(phase["stages"].clone()).unwrap();
    w.q.phase = 3;
    let a = w.p.servants.get_mut("s1").unwrap();
    a.card.id = 203200;
    a.card.level = Field::Actual(80);
    a.card.limit_count = Field::Actual(4);
    let ce = w.p.equips.get_mut("e1").unwrap();
    ce.id = 9405500;
    ce.limit_count = Field::Actual(4);
    w.p.items.extend([
        (1, Field::Actual(1_800_000)),
        (6002, Field::Actual(17)),
        (6102, Field::Actual(5)),
    ]);
    let mut m = member(1);
    m.np = 203201;
    let mut p = Party::default();
    p.slots[0] = Some(m);
    let rules = Rules {
        command_spells: 1,
        ..rule()
    };
    let req = Search {
        parties: vec![p],
        scripts: vec![cmd("b4,#,o14")],
        ..Default::default()
    };
    let result = fgo_solver::solve(&w.env(), &req, &rules).unwrap();
    assert!(result.plans.is_empty());
    assert!(!result.near.is_empty(), "{:?}", result.stats);
    let near = &result.near[0];
    assert_eq!(
        near.deficit,
        Deficit::Gauge {
            seat: 1,
            missing: 500
        }
    );
    let priced = fgo_advisor::advise(
        &w.env(),
        near,
        &rules,
        &AdvisorOptions {
            max_dimensions: 1,
            ..Default::default()
        },
        &[],
    )
    .unwrap();
    assert!(!priced.options.is_empty(), "{:?}", priced.diagnostics);
    let best = &priced.options[0];
    assert_eq!(
        (
            best.upgrades[0].kind.clone(),
            best.upgrades[0].from,
            best.upgrades[0].to
        ),
        (fgo_advisor::Kind::Active(2), 1, 4)
    );
    assert_eq!(best.cost.qp, 1_800_000);
    assert_eq!(best.cost.items, BTreeMap::from([(6002, 17), (6102, 5)]));
    assert_eq!(best.cost.lores, 0);
    assert_eq!(best.inventory.availability, "available");
    assert_eq!(best.inventory.qp.remaining, Some(0));
    assert!(best.replay.zero_random);
    assert_eq!(best.replay.evidence.waves_cleared, 2);
}
