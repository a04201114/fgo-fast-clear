use crate::support::*;
use fgo_catalog::{Refresh, EXPORTS};
use fgo_domain::*;
use fgo_quest::*;
use std::collections::BTreeMap;

#[test]
fn same_revision_phase_refresh_replaces_samples_only_after_success() {
    let (app, mut src) = ready(Region::NA);
    let q = app.phase(&src, Region::NA, 9001, 1).unwrap();
    let path = "/nice/NA/quest/9001/1";
    src.overrides.insert(path.into(), b"truncated".to_vec());
    assert!(fgo_catalog::refresh_phase(&app.store, &src, Region::NA, 9001, 1).is_err());
    assert_eq!(
        app.phase(&src, Region::NA, 9001, 1).unwrap().enemy_hash,
        q.enemy_hash
    );
    let mut new: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture("atlas/shared/quest-9001-1.json")).unwrap())
            .unwrap();
    new["enemyHash"] = serde_json::json!("new sample");
    new["drops"] = serde_json::json!([]);
    src.overrides
        .insert(path.into(), serde_json::to_vec(&new).unwrap());
    let updated = fgo_catalog::refresh_phase(&app.store, &src, Region::NA, 9001, 1).unwrap();
    assert_eq!(updated.enemy_hash.as_deref(), Some("new sample"));
    assert!(app
        .phase(&src, Region::NA, 9001, 1)
        .unwrap()
        .drops
        .is_empty());
}
#[test]
fn release_overwrite_only_marks_its_active_window_conditional() {
    let (_, phase) = battle();
    let mut quest = phase.quest;
    quest.release_overwrites.push(ReleaseOverwrite {
        started_at: Some(200),
        ended_at: Some(300),
    });
    assert_eq!(availability(Region::NA, &quest, 199), Availability::Open);
    assert_eq!(
        availability(Region::NA, &quest, 200),
        Availability::Conditional
    );
    assert_eq!(availability(Region::NA, &quest, 300), Availability::Open);
}

#[test]
fn every_region_uses_its_own_thirteen_export_paths_and_real_phase_projection() {
    let (mut app, mut src) = ready(Region::NA);
    for r in Region::ALL {
        src.calls.borrow_mut().clear();
        // Give each refresh a fresh timestamp to exercise the complete path for NA too.
        src.set_version(r, &format!("unique-{}", r.code()), 1700090000);
        assert_eq!(app.refresh(&src, r).unwrap(), Refresh::Updated);
        let paths = src.calls.borrow();
        assert_eq!(paths.len(), 15);
        for name in EXPORTS {
            assert!(paths.contains(&format!("/export/{}/{name}.json", r.code())));
        }
        drop(paths);
        let phase = app.phase(&src, r, 93000001, 3).unwrap();
        assert_eq!(phase.region, r);
        assert_eq!((phase.quest.id, phase.phase), (93000001, 3));
        let counts: Vec<_> = phase.stages.iter().map(|s| s.enemies.len()).collect();
        if matches!(r, Region::JP | Region::NA) {
            assert_eq!(counts, [1, 2]);
            let enemy = &phase.stages[0].enemies[0];
            assert_eq!(enemy.svt.class_name, "saber");
            assert_eq!(enemy.server_mod.as_ref().unwrap().td_rate, Some(1200));
            assert!(!phase.drops.is_empty());
        } else {
            assert_eq!(counts, [0, 0]);
            assert!(phase.drops.is_empty());
        }
        assert!(src
            .calls
            .borrow()
            .contains(&format!("/nice/{}/quest/93000001/3", r.code())));
        let game = app.data(r).unwrap();
        assert_eq!(game.traits[&1002], "undead");
        assert_eq!(game.constants.grail_cost["3"]["1"].add_lv_max, 5);
        assert_eq!(game.mystic_codes[&1].name, "Fixture Uniform");
    }
}
#[test]
fn unchanged_versions_skip_exports_and_cached_phases_work_offline() {
    let (mut app, mut src) = ready(Region::NA);
    src.calls.borrow_mut().clear();
    assert_eq!(app.refresh(&src, Region::NA).unwrap(), Refresh::Unchanged);
    assert_eq!(*src.calls.borrow(), ["/info"]);
    let first = app.phase(&src, Region::NA, 9001, 1).unwrap();
    src.overrides
        .insert("/info".into(), b"unavailable".to_vec());
    src.calls.borrow_mut().clear();
    let cached = app.phase(&src, Region::NA, 9001, 1).unwrap();
    assert_eq!(first.enemy_hash, cached.enemy_hash);
    assert!(src.calls.borrow().is_empty());
}
#[test]
fn failed_or_mixed_revision_refresh_keeps_previous_complete_catalog() {
    let (mut app, mut src) = ready(Region::NA);
    let original = app.store.version(Region::NA).unwrap().unwrap();
    src.set_version(Region::NA, "changed", original.timestamp);
    src.overrides
        .insert("/export/NA/NiceSvtGrailCost.json".into(), b"[".to_vec());
    assert!(app.refresh(&src, Region::NA).is_err());
    assert_eq!(app.data(Region::NA).unwrap().version, original);
    src.overrides.remove("/export/NA/NiceSvtGrailCost.json");
    let newer = src.overrides["/info"].clone();
    src.set_version(Region::NA, "again", original.timestamp + 2);
    src.info.borrow_mut().push_back(newer);
    assert!(app.refresh(&src, Region::NA).is_err());
    assert_eq!(app.data(Region::NA).unwrap().version, original);
}
#[test]
fn changes_to_either_manifest_field_version_the_cache() {
    let (mut app, mut src) = ready(Region::TW);
    let phase = app.phase(&src, Region::TW, 9001, 1).unwrap();
    let old = phase.version.clone();
    src.set_version(Region::TW, &old.hash, old.timestamp + 1);
    assert_eq!(app.refresh(&src, Region::TW).unwrap(), Refresh::Updated);
    let next = app.data(Region::TW).unwrap().version;
    assert!(app
        .store
        .phase(Region::TW, &next, 9001, 1)
        .unwrap()
        .is_none());
    assert!(app
        .store
        .phase(Region::TW, &old, 9001, 1)
        .unwrap()
        .is_some());
    src.set_version(Region::TW, "hash-only", next.timestamp);
    assert!(app.phase(&src, Region::TW, 9001, 1).is_err());
    assert_eq!(app.refresh(&src, Region::TW).unwrap(), Refresh::Updated);
    assert_eq!(
        app.store
            .game_at(Region::TW, &next)
            .unwrap()
            .unwrap()
            .version,
        next
    );
}
#[test]
fn phase_id_mismatch_never_enters_cache() {
    let (app, mut src) = ready(Region::NA);
    src.overrides.insert(
        "/nice/NA/quest/9002/1".into(),
        std::fs::read(fixture("atlas/shared/quest-9001-1.json")).unwrap(),
    );
    assert!(app.phase(&src, Region::NA, 9002, 1).is_err());
    assert!(app
        .store
        .cached_phases(Region::NA, &app.data(Region::NA).unwrap().version)
        .unwrap()
        .is_empty());
}
#[test]
fn active_event_quests_use_both_windows_and_keep_account_gates_conditional() {
    let (app, _) = ready(Region::JP);
    let game = app.data(Region::JP).unwrap();
    assert!(event_quests(&game, 99).is_empty());
    let list = event_quests(&game, 100);
    assert_eq!(
        list.iter()
            .map(|l| (l.quest.id, l.availability))
            .collect::<Vec<_>>(),
        [
            (9001, Availability::Open),
            (9002, Availability::Conditional)
        ]
    );
    assert!(event_quests(&game, 1000000).is_empty());
    let mut other = game.clone();
    other.events.get_mut(&44).unwrap().war_ids.clear();
    assert_eq!(event_quests(&other, 100).len(), 2);
}
#[test]
fn daily_masks_use_regional_midnight_and_legacy_weekday_anchor() {
    let (app, _) = ready(Region::NA);
    let mut game = app.data(Region::NA).unwrap();
    // 1970-01-04 15:00 UTC is Sunday in NA and Monday in JP.
    let edge = 259200 + 15 * 3600;
    assert_eq!(
        daily_quests(&game, edge)
            .iter()
            .map(|l| l.quest.id)
            .collect::<Vec<_>>(),
        [9011, 9012]
    );
    game.region = Region::JP;
    assert_eq!(daily_quests(&game, edge - 1).len(), 2);
    assert_eq!(
        daily_quests(&game, edge)
            .iter()
            .map(|l| l.quest.id)
            .collect::<Vec<_>>(),
        [9010, 9012]
    );
    let mut old = game.wars[&1002].spots[0].quests[0].clone();
    old.opened_at = edge;
    old.release_conditions = vec![Release {
        kind: "weekday".into(),
        target_id: 0,
        value: 0,
    }];
    assert_eq!(
        availability(Region::JP, &old, edge + 86400),
        Availability::Closed
    );
    assert_eq!(
        availability(Region::JP, &old, edge + 7 * 86400),
        Availability::Open
    );
}
#[test]
fn weighted_counts_per_ap_distinguish_zero_unknown_and_free() {
    let (_, mut p) = battle();
    assert_eq!(
        expected_per_ap(&p, 6001),
        Yield::Known(Ratio {
            numerator: 2u8.into(),
            denominator: 25u8.into()
        })
    );
    assert_eq!(
        expected_per_ap(&p, 6002),
        Yield::Known(Ratio {
            numerator: 0u8.into(),
            denominator: 1u8.into()
        })
    );
    assert_eq!(expected_per_ap(&p, 6003), Yield::UnknownSamples);
    assert_eq!(expected_per_ap(&p, 888), Yield::UnknownSamples);
    p.quest.consume = 0;
    assert_eq!(expected_per_ap(&p, 6001), Yield::NoApCost);
    p.quest.consume = 20;
    p.quest.consume_type = "bp".into();
    assert_eq!(expected_per_ap(&p, 6001), Yield::NoApCost);
}
#[test]
fn reverse_lookup_orders_independent_phases_and_filters_region() {
    let (_, base) = battle();
    let mut cheap = base.clone();
    cheap.quest.consume = 10;
    cheap.phase = 2;
    let mut foreign = base.clone();
    foreign.region = Region::CN;
    let results = material_quests(Region::NA, [&base, &foreign, &cheap], 6001);
    assert_eq!(
        results.iter().map(|(p, _)| p.phase).collect::<Vec<_>>(),
        [2, 1]
    );
    assert!(material_quests(Region::NA, [&base], 50000).is_empty());
}
#[test]
fn timing_keys_keep_manual_zero_costumes_and_unmeasured_fallbacks_distinct() {
    let key = Animation {
        servant: 1100900,
        np: 1100901,
        appearance: Appearance::Costume(1100930),
    };
    let mut overrides = BTreeMap::new();
    let preset = animation_time(key, 3, Targeting::All, &overrides);
    assert_eq!(preset.source, TimingSource::StarterEstimate);
    assert!(preset.provenance.contains("unmeasured"));
    overrides.insert(key, 0);
    assert_eq!(
        animation_time(key, 3, Targeting::All, &overrides).milliseconds,
        0
    );
    assert_eq!(
        animation_time(key, 3, Targeting::All, &overrides).source,
        TimingSource::UserOverride
    );
    let other = Animation {
        appearance: Appearance::Costume(123),
        ..key
    };
    assert_eq!(
        animation_time(other, 3, Targeting::All, &overrides).source,
        TimingSource::HitCountEstimate
    );
    assert_eq!(
        animation_time(other, 5, Targeting::Single, &overrides).milliseconds,
        9000
    );
}
