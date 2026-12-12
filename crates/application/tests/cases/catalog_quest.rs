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
        ..Default::default()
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
        assert_eq!(counts, [1, 2]);
        let enemy = &phase.stages[0].enemies[0];
        assert_eq!(enemy.svt.class_name, "saber");
        assert_eq!(enemy.server_mod.as_ref().unwrap().td_rate, Some(1200));
        if matches!(r, Region::JP | Region::NA) {
            assert_eq!(phase.enemy_source_region, None);
            assert!(!phase.drops.is_empty());
        } else {
            assert_eq!(phase.enemy_source_region, Some(Region::JP));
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
fn regional_daily_resets_and_release_overwrites_match_each_server_clock() {
    let (app, _) = ready(Region::JP);
    let base = app.data(Region::JP).unwrap();
    // 2026-12-11 15:30:00 UTC:
    // - JP / KR (UTC+9): Saturday 00:30 (day = 6, bit 128)
    // - TW / CN (UTC+8): Friday 23:30 (day = 5, bit 64)
    // - NA (UTC+0): Friday 15:30 (day = 5, bit 64)
    let fri_1530 = 1_797_003_000_i64;
    // 2026-12-11 16:30:00 UTC:
    // - JP / KR / TW / CN: Saturday (day = 6)
    // - NA: Friday (day = 5)
    let fri_1630 = 1_797_006_600_i64;
    assert_eq!(weekday(Region::JP, fri_1530), 6);
    assert_eq!(weekday(Region::KR, fri_1530), 6);
    assert_eq!(weekday(Region::TW, fri_1530), 5);
    assert_eq!(weekday(Region::CN, fri_1530), 5);
    assert_eq!(weekday(Region::NA, fri_1530), 5);
    assert_eq!(weekday(Region::TW, fri_1630), 6);
    assert_eq!(weekday(Region::CN, fri_1630), 6);
    assert_eq!(weekday(Region::NA, fri_1630), 5);

    let mut template = base.wars[&1002].spots[0].quests[0].clone();
    template.opened_at = 1_700_000_000;
    template.closed_at = 1_900_000_000;
    template.release_overwrites.clear();

    // Friday-only quest (bit 64)
    let mut fri_q = template.clone();
    fri_q.id = 9101;
    fri_q.release_conditions = vec![Release {
        kind: "weekdays".into(),
        target_id: 1 << 6,
        value: 0,
    }];
    // Saturday-only quest (bit 128)
    let mut sat_q = template.clone();
    sat_q.id = 9102;
    sat_q.release_conditions = vec![Release {
        kind: "weekdays".into(),
        target_id: 1 << 7,
        value: 0,
    }];
    // Treasure vault ("date", value=0) is open every day without being conditional
    let mut qp_q = template.clone();
    qp_q.id = 9103;
    qp_q.release_conditions = vec![Release {
        kind: "date".into(),
        target_id: 0,
        value: 0,
    }];
    // Future date-gated quest (value > now) stays closed
    let mut future_q = template.clone();
    future_q.id = 9104;
    future_q.release_conditions = vec![Release {
        kind: "date".into(),
        target_id: 0,
        value: fri_1630,
    }];
    // Thursday-only quest with an active all-days campaign overwrite (priority 30, weekdays=254)
    let mut campaign_q = template.clone();
    campaign_q.id = 9105;
    campaign_q.release_conditions = vec![Release {
        kind: "weekdays".into(),
        target_id: 1 << 5,
        value: 0,
    }];
    campaign_q.release_overwrites = vec![
        ReleaseOverwrite {
            priority: Some(10),
            cond_type: Some("weekdays".into()),
            cond_id: Some(1 << 2),
            cond_num: Some(0),
            started_at: Some(fri_1530 - 3600),
            ended_at: Some(fri_1630 + 3600),
        },
        ReleaseOverwrite {
            priority: Some(30),
            cond_type: Some("weekdays".into()),
            cond_id: Some(254),
            cond_num: Some(0),
            started_at: Some(fri_1530 - 3600),
            ended_at: Some(fri_1630 + 3600),
        },
    ];

    let mut game = base.clone();
    game.wars.get_mut(&1002).unwrap().spots[0].quests =
        vec![fri_q, sat_q, qp_q, future_q, campaign_q];

    let ids = |r: Region, now: i64| -> Vec<(Id, Availability)> {
        let mut g = game.clone();
        g.region = r;
        daily_quests(&g, now)
            .into_iter()
            .map(|l| (l.quest.id, l.availability))
            .collect()
    };

    // At 15:30 UTC: JP/KR already rolled to Saturday; TW/CN/NA are still Friday
    assert_eq!(
        ids(Region::JP, fri_1530),
        vec![
            (9102, Availability::Open),
            (9103, Availability::Open),
            (9105, Availability::Open)
        ]
    );
    assert_eq!(ids(Region::KR, fri_1530), ids(Region::JP, fri_1530));
    assert_eq!(
        ids(Region::TW, fri_1530),
        vec![
            (9101, Availability::Open),
            (9103, Availability::Open),
            (9105, Availability::Open)
        ]
    );
    assert_eq!(ids(Region::CN, fri_1530), ids(Region::TW, fri_1530));
    assert_eq!(ids(Region::NA, fri_1530), ids(Region::TW, fri_1530));

    // At 16:30 UTC: TW/CN roll to Saturday and future_q opens; NA is still Friday
    assert_eq!(
        ids(Region::TW, fri_1630),
        vec![
            (9102, Availability::Open),
            (9103, Availability::Open),
            (9104, Availability::Open),
            (9105, Availability::Open)
        ]
    );
    assert_eq!(
        ids(Region::NA, fri_1630),
        vec![
            (9101, Availability::Open),
            (9103, Availability::Open),
            (9104, Availability::Open),
            (9105, Availability::Open)
        ]
    );
}
#[test]
fn event_quests_exclude_permanent_story_and_shop_wars_and_isolate_regions() {
    let (mut app, mut src) = ready(Region::JP);
    // Sync TW with a distinct event war & ended/future events while JP has none active
    let mut tw_events: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(fixture("atlas/shared/nice_event.json")).unwrap())
            .unwrap();
    tw_events[0]["id"] = serde_json::json!(80520);
    tw_events[0]["type"] = serde_json::json!("eventQuest");
    tw_events[0]["startedAt"] = serde_json::json!(1000);
    tw_events[0]["endedAt"] = serde_json::json!(2000);
    tw_events[0]["warIds"] = serde_json::json!([8393]);
    tw_events.push(serde_json::json!({
        "id": 80421,
        "name": "Lostbelt No.7",
        "type": "eventQuest",
        "startedAt": 100,
        "endedAt": 9999999,
        "warIds": [311]
    }));
    tw_events.push(serde_json::json!({
        "id": 80379,
        "name": "Main Interlude",
        "type": "eventQuest",
        "startedAt": 100,
        "endedAt": 9999999,
        "warIds": [9136]
    }));
    tw_events.push(serde_json::json!({
        "id": 80999,
        "name": "Future Event",
        "type": "eventQuest",
        "startedAt": 3000,
        "endedAt": 4000,
        "warIds": [8499]
    }));
    src.overrides.insert(
        "/export/TW/nice_event.json".into(),
        serde_json::to_vec(&tw_events).unwrap(),
    );
    let tw_wars = serde_json::json!([
        {
            "id": 8393,
            "eventId": 80520,
            "name": "TW Ongoing Event",
            "flags": ["isEvent"],
            "spots": [{
                "id": 1,
                "quests": [
                    {
                        "id": 94001,
                        "name": "TW Active Event Quest",
                        "type": "event",
                        "warId": 8393,
                        "consumeType": "ap",
                        "consume": 40,
                        "openedAt": 1000,
                        "closedAt": 2000,
                        "phases": [1],
                        "releaseConditions": [],
                        "releaseOverwrites": []
                    },
                    {
                        "id": 94002,
                        "name": "TW Future Subquest",
                        "type": "event",
                        "warId": 8393,
                        "consumeType": "ap",
                        "consume": 40,
                        "openedAt": 1800,
                        "closedAt": 2000,
                        "phases": [1],
                        "releaseConditions": [],
                        "releaseOverwrites": []
                    }
                ]
            }]
        },
        {
            "id": 311,
            "eventId": 80421,
            "name": "Lostbelt No.7",
            "flags": ["mainScenario"],
            "spots": [{
                "id": 2,
                "quests": [{
                    "id": 93031,
                    "name": "LB7 Free Quest",
                    "type": "free",
                    "warId": 311,
                    "consumeType": "ap",
                    "consume": 21,
                    "openedAt": 100,
                    "closedAt": 9999999,
                    "phases": [1],
                    "releaseConditions": [],
                    "releaseOverwrites": []
                }]
            }]
        },
        {
            "id": 9136,
            "eventId": 80379,
            "name": "Main Interlude Shop War",
            "flags": ["isEvent", "shop"],
            "spots": [{
                "id": 3,
                "quests": [{
                    "id": 94071,
                    "name": "Shop Interlude Quest",
                    "type": "main",
                    "warId": 9136,
                    "consumeType": "ap",
                    "consume": 5,
                    "openedAt": 100,
                    "closedAt": 9999999,
                    "phases": [1],
                    "releaseConditions": [],
                    "releaseOverwrites": []
                }]
            }]
        },
        {
            "id": 8499,
            "eventId": 80999,
            "name": "Future War",
            "flags": ["isEvent"],
            "spots": [{
                "id": 4,
                "quests": [{
                    "id": 94999,
                    "name": "Future Event Quest",
                    "type": "event",
                    "warId": 8499,
                    "consumeType": "ap",
                    "consume": 40,
                    "openedAt": 3000,
                    "closedAt": 4000,
                    "phases": [1],
                    "releaseConditions": [],
                    "releaseOverwrites": []
                }]
            }]
        }
    ]);
    src.overrides.insert(
        "/export/TW/nice_war.json".into(),
        serde_json::to_vec(&tw_wars).unwrap(),
    );
    app.refresh(&src, Region::TW).unwrap();

    // At now=1500: TW sees ONLY its ongoing limited event quest 94001 (not future 94002, not LB7, not Main Interlude, not future war, not JP's 9001!)
    let tw = app.list_quests(Region::TW, 1500).unwrap();
    assert_eq!(tw.region, Region::TW);
    assert_eq!(tw.reset_offset_seconds, 8 * 3600);
    assert_eq!(
        tw.event.iter().map(|e| e.quest.id).collect::<Vec<_>>(),
        vec![94001]
    );
    // LB7 free quest moves into `free`
    assert_eq!(
        tw.free.iter().map(|e| e.quest.id).collect::<Vec<_>>(),
        vec![93031]
    );
    // After TW event ends (now=2500): TW has no ongoing limited event quests
    let tw_after = app.list_quests(Region::TW, 2500).unwrap();
    assert!(tw_after.event.is_empty());

    // Strict server isolation: JP still sees ONLY JP's fixture event quests (9001, 9002), never TW's 94001
    let jp = app.list_quests(Region::JP, 1500).unwrap();
    assert_eq!(jp.region, Region::JP);
    assert_eq!(jp.reset_offset_seconds, 9 * 3600);
    assert_eq!(
        jp.event.iter().map(|e| e.quest.id).collect::<Vec<_>>(),
        vec![9001, 9002]
    );
}
#[test]
fn non_jp_empty_enemies_fallback_to_jp_for_simulation_and_solver_without_breaking_region_isolation()
{
    use fgo_application::*;

    for (region, expected_name) in [
        (Region::TW, "宅邸殘跡"),
        (Region::CN, "宅邸残迹"),
        (Region::KR, "집터"),
    ] {
        let (mut app, mut src) = ready(region);
        // Only the selected non-JP region is synced; JP catalog is NEVER synced in Store.
        assert!(app.store.version(Region::JP).unwrap().is_none());

        // Replace regional event list with a region-only event so we can verify list isolation after fallback.
        let regional_events = serde_json::json!([{
            "id": 88001,
            "name": format!("{} Only Event", region.code()),
            "type": "eventQuest",
            "startedAt": 1000,
            "endedAt": 2000,
            "warIds": [8801]
        }]);
        let regional_wars = serde_json::json!([{
            "id": 8801,
            "eventId": 88001,
            "name": format!("{} Only War", region.code()),
            "flags": ["isEvent"],
            "spots": [{
                "id": 1,
                "quests": [{
                    "id": 98001,
                    "name": format!("{} Local Event Quest", region.code()),
                    "type": "event",
                    "warId": 8801,
                    "consumeType": "ap",
                    "consume": 40,
                    "openedAt": 1000,
                    "closedAt": 2000,
                    "phases": [1],
                    "releaseConditions": [],
                    "releaseOverwrites": []
                }]
            }]
        }]);
        let mut planner_servants: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(fixture("planner/nice_servant.json")).unwrap())
                .unwrap();
        for servant in &mut planner_servants {
            if let Some(curve) = servant["atkGrowth"].as_array_mut() {
                for atk in curve {
                    *atk = serde_json::json!(atk.as_u64().unwrap() * 10);
                }
            }
        }
        src.overrides.insert(
            format!("/export/{}/nice_servant.json", region.code()),
            serde_json::to_vec(&planner_servants).unwrap(),
        );
        src.overrides.insert(
            format!("/export/{}/nice_equip.json", region.code()),
            std::fs::read(fixture("planner/nice_equip.json")).unwrap(),
        );
        src.overrides.insert(
            format!("/export/{}/nice_mystic_code.json", region.code()),
            std::fs::read(fixture("planner/nice_mystic_code.json")).unwrap(),
        );
        src.overrides.insert(
            format!("/export/{}/nice_event.json", region.code()),
            serde_json::to_vec(&regional_events).unwrap(),
        );
        src.overrides.insert(
            format!("/export/{}/nice_war.json", region.code()),
            serde_json::to_vec(&regional_wars).unwrap(),
        );
        src.set_version(region, &format!("fallback-{}", region.code()), 1700099999);
        assert_eq!(app.refresh(&src, region).unwrap(), Refresh::Updated);
        src.calls.borrow_mut().clear();

        let phase = app.phase(&src, region, 93000001, 3).unwrap();
        assert_eq!(phase.region, region);
        assert_eq!(phase.quest.id, 93000001);
        assert_eq!(phase.phase, 3);
        assert_eq!(phase.quest.name, expected_name);
        assert_eq!(phase.enemy_source_region, Some(Region::JP));
        assert!(phase.drops.is_empty());
        assert_eq!(
            phase
                .stages
                .iter()
                .map(|s| s.enemies.len())
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        let w1 = &phase.stages[0].enemies[0];
        assert_eq!(w1.hp, 808);
        assert_eq!(w1.svt.class_name, "saber");
        assert_eq!(w1.svt.attribute, "human");
        assert!(w1.traits.iter().any(|t| t.id == 1002));
        assert_eq!(w1.server_mod.as_ref().unwrap().td_rate, Some(1200));

        // Fallback queried JP quest phase only — never synced JP catalog exports.
        let calls = src.calls.borrow().clone();
        assert!(calls.contains(&format!("/nice/{}/quest/93000001/3", region.code())));
        assert!(calls.contains(&"/nice/JP/quest/93000001/3".to_owned()));
        assert!(!calls.iter().any(|c| c.starts_with("/export/JP/")));
        assert!(app.store.version(Region::JP).unwrap().is_none());

        // Cached fallback phase works completely offline without additional network calls.
        src.calls.borrow_mut().clear();
        let cached = app.phase(&src, region, 93000001, 3).unwrap();
        assert_eq!(cached.enemy_source_region, Some(Region::JP));
        assert!(src.calls.borrow().is_empty());

        // Import Box and verify simulator preview, plan replay, and solver all succeed on the fallback quest.
        let box_bytes = std::fs::read(fixture("planner/box.json")).unwrap();
        app.import_selected(
            &ImportSelection {
                region,
                profile: "planner".into(),
                format: Format::Manual,
                user_index: None,
            },
            &box_bytes,
        )
        .unwrap();

        let preview = app
            .preview(
                &src,
                PreviewRequest {
                    region,
                    profile: "planner",
                    copy: "s1",
                    equip_copy: Some("e1"),
                    quest: 93000001,
                    phase: 3,
                    wave: 1,
                    np: 1011,
                    target: None,
                    attack_override: None,
                    effects: Default::default(),
                    defenses: Default::default(),
                },
            )
            .unwrap();
        assert!(preview.wave.cleared);
        assert_eq!(preview.wave.enemies.len(), 1);
        assert!(preview.wave.refund > 0);

        let party = Party {
            slots: std::array::from_fn(|i| {
                let n = i + 1;
                Some(Member {
                    unit: Unit::Owned {
                        copy: format!("s{n}"),
                        ce: Some(format!("e{n}")),
                    },
                    np: (100 + n as u32) * 10 + 1,
                    skill_ids: [None; 3],
                    appearance: None,
                })
            }),
            mystic_code: Some(20),
        };
        let script = Script {
            turns: vec![
                Turn {
                    wave: 1,
                    actions: vec![Action::Np { seat: 1 }],
                },
                Turn {
                    wave: 2,
                    actions: vec![Action::Np { seat: 2 }],
                },
            ],
        };
        let context = ContextRequest {
            region,
            profile: "planner".into(),
            quest: 93000001,
            phase: 3,
            rules: Rules::default(),
            pacing: Pacing::default(),
        };
        let replay = app
            .simulate_plan(
                &src,
                &PlanInput {
                    context: context.clone(),
                    party: party.clone(),
                    script: script.clone(),
                },
            )
            .unwrap();
        assert!(replay.cleared);
        assert!(replay.zero_random);

        let solved = app
            .search_plans(
                &src,
                &SearchInput {
                    context,
                    search: Search {
                        parties: vec![party],
                        scripts: vec![script],
                        ..Default::default()
                    },
                },
            )
            .unwrap();
        assert!(!solved.plans.is_empty());
        assert!(solved.plans[0].replay.cleared);

        // Server quest list remains strictly isolated to the selected region (never mixes JP quests).
        let listed = app.list_quests(region, 1500).unwrap();
        assert_eq!(listed.region, region);
        assert_eq!(
            listed.event.iter().map(|e| e.quest.id).collect::<Vec<_>>(),
            vec![98001]
        );
    }
}
#[test]
fn cross_region_fallback_handles_empty_stages_secondary_na_stale_cache_and_missing_jp() {
    // 1) TW empty stages[] falls back to JP
    let (app, mut src) = ready(Region::TW);
    let mut tw_empty_stages: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture("atlas/TW/quest-93000001-3.json")).unwrap())
            .unwrap();
    tw_empty_stages["stages"] = serde_json::json!([]);
    src.overrides.insert(
        "/nice/TW/quest/93000001/3".into(),
        serde_json::to_vec(&tw_empty_stages).unwrap(),
    );
    let phase = app.phase(&src, Region::TW, 93000001, 3).unwrap();
    assert_eq!(phase.region, Region::TW);
    assert_eq!(phase.quest.name, "宅邸殘跡");
    assert_eq!(phase.enemy_source_region, Some(Region::JP));
    assert_eq!(phase.stages.len(), 2);

    // 2) TW empty enemies + JP missing/empty falls back to NA
    let (app, mut src) = ready(Region::TW);
    src.overrides.insert(
        "/nice/JP/quest/93000001/3".into(),
        std::fs::read(fixture("atlas/TW/quest-93000001-3.json")).unwrap(),
    );
    let phase = app.phase(&src, Region::TW, 93000001, 3).unwrap();
    assert_eq!(phase.region, Region::TW);
    assert_eq!(phase.quest.name, "宅邸殘跡");
    assert_eq!(phase.enemy_source_region, Some(Region::NA));
    assert_eq!(phase.stages[0].enemies[0].hp, 808);
    assert!(phase.drops.is_empty());

    // 3) NA empty enemies falls back to JP
    let (app, mut src) = ready(Region::NA);
    let mut na_empty: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture("atlas/NA/quest-93000001-3.json")).unwrap())
            .unwrap();
    na_empty["stages"] = serde_json::json!([]);
    src.overrides.insert(
        "/nice/NA/quest/93000001/3".into(),
        serde_json::to_vec(&na_empty).unwrap(),
    );
    let phase = app.phase(&src, Region::NA, 93000001, 3).unwrap();
    assert_eq!(phase.region, Region::NA);
    assert_eq!(phase.quest.name, "The Residential Ruin");
    assert_eq!(phase.enemy_source_region, Some(Region::JP));
    assert_eq!(phase.stages.len(), 2);
    assert!(!phase.drops.is_empty());

    // 4) Legacy cached empty TW snapshot self-heals on next phase load
    let (app, src) = ready(Region::TW);
    let tw_version = app.store.version(Region::TW).unwrap().unwrap();
    let tw_raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture("atlas/TW/quest-93000001-3.json")).unwrap())
            .unwrap();
    let legacy = QuestSnapshot {
        region: Region::TW,
        version: tw_version,
        quest: serde_json::from_value(tw_raw).unwrap(),
        phase: 3,
        enemy_hash: None,
        enemy_source_region: None,
        stages: vec![
            Stage {
                wave: 1,
                enemies: vec![],
            },
            Stage {
                wave: 2,
                enemies: vec![],
            },
        ],
        drops: vec![],
    };
    app.store.save_phase(&legacy).unwrap();
    let healed = app.phase(&src, Region::TW, 93000001, 3).unwrap();
    assert_eq!(healed.enemy_source_region, Some(Region::JP));
    assert_eq!(healed.stages[0].enemies.len(), 1);
    assert_eq!(healed.stages[1].enemies.len(), 2);

    // 5) When JP and NA also lack enemies, returns snapshot without crashing and reports no fallback
    let (app, mut src) = ready(Region::TW);
    let empty_bytes = std::fs::read(fixture("atlas/TW/quest-93000001-3.json")).unwrap();
    src.overrides
        .insert("/nice/JP/quest/93000001/3".into(), empty_bytes.clone());
    src.overrides
        .insert("/nice/NA/quest/93000001/3".into(), empty_bytes);
    let unresolved = app.phase(&src, Region::TW, 93000001, 3).unwrap();
    assert_eq!(unresolved.region, Region::TW);
    assert_eq!(unresolved.enemy_source_region, None);
    assert!(unresolved.stages.iter().all(|s| s.enemies.is_empty()));

    // 6) JP itself never falls back to NA when JP has empty enemies
    let (app, mut src) = ready(Region::JP);
    let mut jp_empty: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture("atlas/JP/quest-93000001-3.json")).unwrap())
            .unwrap();
    jp_empty["stages"] = serde_json::json!([]);
    src.overrides.insert(
        "/nice/JP/quest/93000001/3".into(),
        serde_json::to_vec(&jp_empty).unwrap(),
    );
    src.calls.borrow_mut().clear();
    let jp_phase = app.phase(&src, Region::JP, 93000001, 3).unwrap();
    assert_eq!(jp_phase.enemy_source_region, None);
    assert!(jp_phase.stages.is_empty());
    assert!(!src
        .calls
        .borrow()
        .iter()
        .any(|p| p.starts_with("/nice/NA/")));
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
