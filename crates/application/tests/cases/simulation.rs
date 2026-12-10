use crate::support::*;
use fgo_domain::*;
use fgo_simulator::*;

fn arts() -> Attack {
    Attack {
        servant_id: 101,
        np_id: 1001,
        np_level: 1,
        total_attack: 1001,
        target: None,
        effects: Default::default(),
        defenses: Default::default(),
    }
}
#[test]
fn minimum_aoe_exact_thresholds_hit_remainders_and_refund() {
    let (game, q) = battle();
    let r = simulate_np(&game, &q, 1, &arts()).unwrap();
    // floor(1001 * .23 * .9) = 207. The first two shares are floor(33.12), floor(68.31).
    assert_eq!(
        r.enemies
            .iter()
            .map(|e| (e.id, e.total_damage, e.hp_remaining))
            .collect::<Vec<_>>(),
        [(11, 207, 0), (12, 207, 0), (13, 207, 1)]
    );
    let trace = |e: &EnemyResult| {
        e.hits
            .iter()
            .map(|h| (h.hp_before, h.damage, h.hp_after, h.overkill, h.refund))
            .collect::<Vec<_>>()
    };
    // 51 * 3 * .9 = 137.7 -> 137; 137 * 1.5 = 205.5 -> 205.
    assert_eq!(
        trace(&r.enemies[0]),
        [
            (101, 33, 68, false, 137),
            (68, 68, 0, true, 205),
            (0, 106, 0, true, 205)
        ]
    );
    assert_eq!(
        trace(&r.enemies[1]),
        [
            (102, 33, 69, false, 153),
            (69, 68, 1, false, 153),
            (1, 106, 0, true, 229)
        ]
    );
    assert_eq!(
        trace(&r.enemies[2]),
        [
            (208, 33, 175, false, 122),
            (175, 68, 107, false, 122),
            (107, 106, 1, false, 122)
        ]
    );
    assert_eq!(r.refund, 1448);
    assert!(!r.cleared);
    assert_eq!(simulate_np(&game, &q, 1, &arts()).unwrap(), r);
}
#[test]
fn minimum_roll_changes_first_hit_overkill_and_exact_total_kills() {
    let (game, mut q) = battle();
    q.stages[0].enemies[0].hp = 34;
    q.stages[0].enemies[1].hp = 33;
    q.stages[0].enemies[2].hp = 207;
    let r = simulate_np(&game, &q, 1, &arts()).unwrap();
    // At a 1.0 roll the first share would be 36, while the minimum deals 33.
    assert!(!r.enemies[0].hits[0].overkill);
    assert!(r.enemies[1].hits[0].overkill);
    assert!(r.enemies[2].hits[2].overkill);
    assert!(r.cleared);
}
#[test]
fn normalized_non_100_distribution_assigns_residual_to_last_hit() {
    let (mut game, q) = battle();
    game.servants.get_mut(&101).unwrap().noble_phantasms[0].np_distribution = vec![33, 33, 67, 67];
    let mut a = arts();
    a.total_attack = 0;
    a.effects.flat_damage = 15228;
    let r = simulate_np(&game, &q, 1, &a).unwrap();
    // Independent published 15,228 / 200-weight hit distribution.
    assert_eq!(
        r.enemies[0]
            .hits
            .iter()
            .map(|h| h.damage)
            .collect::<Vec<_>>(),
        [2512, 2512, 5101, 5103]
    );
}
#[test]
fn buster_class_attribute_grouped_buffs_and_flat_cut_at_end() {
    let (game, q) = battle();
    let mut a = Attack {
        servant_id: 102,
        np_id: 1002,
        np_level: 1,
        total_attack: 10000,
        target: Some(12),
        effects: Effects {
            attack_up: 200,
            card_up: 250,
            np_damage_up: 100,
            power_up: 200,
            trait_power: Some((1002, 200)),
            flat_damage: 33,
            ..Default::default()
        },
        defenses: Default::default(),
    };
    a.defenses.insert(
        12,
        Defense {
            defense_up: 100,
            card_resist: 50,
            special_defense: 200,
            flat_cut: 11,
        },
    );
    // 10,000 * 2 * 1.5 * 1.2 * 1.1 * 1.5 * .9 * .9 * .23 * 1.1 * .8 * 1.5 = 14,607.4104.
    let r = simulate_np(&game, &q, 1, &a).unwrap();
    assert_eq!(
        (
            r.enemies[1].total_damage,
            r.enemies[1].hits[0].refund,
            r.refund
        ),
        (14629, 0, 0)
    );
    assert!(r.enemies[0].hits.is_empty());
    assert_eq!(r.enemies[0].hp_remaining, 101);
    assert_eq!(r.enemies[2].hp_remaining, 208);
}
#[test]
fn quick_pierce_and_distinct_card_gain_modifiers() {
    let (game, mut q) = battle();
    q.stages[0].enemies[0].server_mod.as_mut().unwrap().td_rate = Some(1200);
    let mut a = arts();
    a.np_id = 1003;
    a.total_attack = 1000;
    a.target = Some(11);
    a.effects.refund_card_up = 200;
    a.effects.np_gain_up = 500;
    a.defenses.insert(
        11,
        Defense {
            defense_up: 800,
            ..Default::default()
        },
    );
    let r = simulate_np(&game, &q, 1, &a).unwrap();
    // Quick damage floor(1000 * .8 * .9 * .23) = 165. Pierce bypasses the +80% DEF.
    // 57 * 1.2 * 1.2 * 1.5 -> 123, then killing hit -> 184 hundredths.
    assert_eq!(r.enemies[0].total_damage, 165);
    assert_eq!(r.refund, 184);
}
#[test]
fn attacking_and_defending_pick_different_per_mille_enemy_fields() {
    let (game, mut q) = battle();
    let enemy = q.stages[0].enemies[0].server_mod.as_mut().unwrap();
    assert_eq!(
        defending_refund(301, enemy, 100, 0, true, &game.constants).unwrap(),
        247
    );
    enemy.td_rate = Some(0);
    assert_eq!(
        defending_refund(301, enemy, 100, 0, false, &game.constants).unwrap(),
        165
    );
    let r = simulate_np(&game, &q, 1, &arts()).unwrap();
    assert!(r.enemies[0].hits.iter().all(|h| h.refund == 0));
    assert_eq!(r.refund, 901);
}
#[test]
fn support_zero_refund_without_fabricating_missing_server_modifiers() {
    let (mut game, mut q) = battle();
    q.stages[0].enemies[0].server_mod = None;
    assert!(simulate_np(&game, &q, 1, &arts()).is_err());
    game.servants.get_mut(&101).unwrap().noble_phantasms[0]
        .np_gain
        .np[0] = 0;
    let r = simulate_np(&game, &q, 1, &arts()).unwrap();
    assert_eq!(r.refund, 0);
}
#[test]
fn guaranteed_pre_damage_np_buff_and_np_level_lookup() {
    let (mut game, q) = battle();
    let np = &mut game.servants.get_mut(&101).unwrap().noble_phantasms[0];
    let f: NpFunction=serde_json::from_value(serde_json::json!({"funcType":"addStateShort","funcTargetType":"self",
        "buffs":[{"type":"upNpdamage","ckSelfIndv":[],"ckOpIndv":[]}],"svals":[{"Rate":1000,"Value":200},{"Rate":1000,"Value":200}]})).unwrap();
    np.functions.insert(0, f);
    np.np_gain.np[1] = 42;
    let mut a = arts();
    a.np_level = 2;
    let r = simulate_np(&game, &q, 1, &a).unwrap(); // floor(1001 * 1.5 * .9 * .23 * 1.2)
    assert_eq!(r.enemies[0].total_damage, 372);
    assert_eq!(r.enemies[0].hits[0].refund, 113);
}
#[test]
fn invalid_wave_targets_and_unsupported_pre_effects_return_errors() {
    let (mut game, mut q) = battle();
    let a = arts();
    assert!(simulate_np(&game, &q, 2, &a).is_err());
    let mut wrong = a.clone();
    wrong.target = Some(12);
    assert!(simulate_np(&game, &q, 1, &wrong).is_err());
    wrong.np_id = 1003;
    wrong.target = Some(88);
    assert!(simulate_np(&game, &q, 1, &wrong).is_err());
    let f = serde_json::from_value(
        serde_json::json!({"funcType":"instantDeath","funcTargetType":"enemyAll","svals":[]}),
    )
    .unwrap();
    game.servants.get_mut(&101).unwrap().noble_phantasms[0]
        .functions
        .insert(0, f);
    assert!(simulate_np(&game, &q, 1, &a)
        .unwrap_err()
        .to_string()
        .contains("unsupported"));
    q.stages[0].enemies.clear();
    assert!(simulate_np(&game, &q, 1, &a)
        .unwrap_err()
        .to_string()
        .contains("roster unavailable"));
}
