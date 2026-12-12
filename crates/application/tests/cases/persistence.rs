use crate::support::*;
use fgo_application::{Backend, PreviewRequest};
use fgo_domain::*;
use fgo_storage::Store;
use rusqlite::Connection;

#[test]
fn timing_override_and_manual_box_survive_reopening_and_preserve_atk_provenance() {
    let temp = TempDb::new();
    let src = Fixtures::default();
    let key = Animation {
        servant: 101,
        np: 1001,
        appearance: Appearance::Costume(1234),
    };
    {
        let mut app = Backend::open(&temp.0).unwrap();
        app.refresh(&src, Region::NA).unwrap();
        let input = serde_json::from_value(
            serde_json::json!({"servants":[{"id":101,"copy":"a","level":2}]}),
        )
        .unwrap();
        app.preset(Region::NA, "saved", &input).unwrap();
        app.use_preset(Region::NA, "saved", "sim").unwrap();
        app.store
            .set_timing_override(Region::NA, key, 10000)
            .unwrap();
        app.store.set_timing_override(Region::NA, key, 0).unwrap();
    }
    let app = Backend::open(&temp.0).unwrap();
    let timing = animation_time(
        key,
        3,
        Targeting::All,
        &app.store.timing_overrides(Region::NA).unwrap(),
    );
    assert_eq!(
        (timing.source, timing.milliseconds),
        (TimingSource::UserOverride, 0)
    );
    assert!(app.store.timing_overrides(Region::JP).unwrap().is_empty());
    let result = app
        .preview(
            &src,
            PreviewRequest {
                region: Region::NA,
                profile: "sim",
                copy: "a",
                equip_copy: None,
                quest: 9001,
                phase: 1,
                wave: 1,
                np: 1001,
                target: None,
                attack_override: None,
                effects: Default::default(),
                defenses: Default::default(),
            },
        )
        .unwrap();
    assert_eq!(result.attack, Field::Assumed(901));
    assert_eq!(result.np_level, Field::Assumed(1));
}
#[test]
fn material_lookup_loads_candidates_once_and_reports_unsampled_phases() {
    let (app, src) = ready(Region::KR);
    let result = app
        .material_lookup(
            &src,
            Region::KR,
            6001,
            &[(93000001, 3), (9001, 1), (9001, 1)],
        )
        .unwrap();
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].0, 9001);
    assert_eq!(result.unknown, [(93000001, 3)]);
    assert_eq!(
        src.calls
            .borrow()
            .iter()
            .filter(|p| p.starts_with("/nice/KR/"))
            .count(),
        2
    );
    // KR 93000001/3 lacks enemy data so it borrows JP enemy waves without mixing JP drops into KR.
    assert!(src
        .calls
        .borrow()
        .contains(&"/nice/JP/quest/93000001/3".to_owned()));
}

#[test]
fn reopened_database_import_to_cached_phase_to_fixed_point_preview_in_every_region() {
    let temp = TempDb::new();
    let source = Fixtures::default();
    {
        let mut app = Backend::open(&temp.0).unwrap();
        for region in Region::ALL {
            app.refresh(&source, region).unwrap();
            app.import(
                region,
                "same local profile",
                &import_fixture("toplogin.json.gz"),
                None,
            )
            .unwrap();
            let q = app.phase(&source, region, 9001, 1).unwrap();
            assert_eq!(q.quest.consume, 20);
            app.phase(&source, region, 93000001, 3).unwrap();
        }
    }
    let mut offline = Fixtures::default();
    offline
        .overrides
        .insert("/info".into(), b"unavailable".to_vec());
    let app = Backend::open(&temp.0).unwrap();
    for region in Region::ALL {
        let p = app
            .preview(
                &offline,
                PreviewRequest {
                    region,
                    profile: "same local profile",
                    copy: "9000000001",
                    equip_copy: Some("43"),
                    quest: 9001,
                    phase: 1,
                    wave: 1,
                    np: 1001,
                    target: None,
                    attack_override: None,
                    effects: Default::default(),
                    defenses: Default::default(),
                },
            )
            .unwrap();
        assert_eq!(p.attack, Field::Actual(1001));
        assert_eq!(p.wave.refund, 1448);
        assert_eq!(p.np_level, Field::Actual(1));
        assert!(p.assumptions.is_empty());
        let v = app.data(region).unwrap().version;
        let cached = app.store.cached_phases(region, &v).unwrap();
        assert_eq!(cached.len(), 2);
        assert!(cached.iter().all(|p| p.region == region));
        let rates = fgo_quest::material_quests(region, &cached, 6001);
        assert!(rates.iter().any(|(p, _)| p.quest.id == 9001));
    }
    assert!(offline.calls.borrow().is_empty());
}
#[test]
fn player_revisions_preserve_old_state_and_rejected_import_has_no_partial_write() {
    let (app, _) = ready(Region::NA);
    let old = app
        .import(Region::NA, "player", &import_fixture("toplogin.json"), None)
        .unwrap();
    let latest = app
        .import(
            Region::NA,
            "player",
            &import_fixture("chaldea-v4.json"),
            None,
        )
        .unwrap();
    assert!(latest > old);
    assert!(app.import(Region::NA, "player", b"corrupt", None).is_err());
    assert_eq!(
        app.store
            .player(Region::NA, "player")
            .unwrap()
            .unwrap()
            .origin,
        Origin::ChaldeaV4
    );
    assert_eq!(
        app.store
            .player_at(Region::NA, "player", old)
            .unwrap()
            .unwrap()
            .origin,
        Origin::Toplogin
    );
    assert!(app
        .store
        .player_at(Region::TW, "player", old)
        .unwrap()
        .is_none());
}
#[test]
fn migrates_v1_in_place_and_refuses_future_schema() {
    let temp = TempDb::new();
    {
        let legacy = Connection::open(&temp.0).unwrap();
        legacy
            .execute_batch(include_str!(
                "../../../storage/migrations/001_catalog_and_box.sql"
            ))
            .unwrap();
        legacy.pragma_update(None, "user_version", 1).unwrap();
        let p = PlayerSnapshot::new(Region::JP, "legacy".into(), Origin::Toplogin);
        legacy
            .execute(
                "INSERT INTO player_snapshots(region,profile,data) VALUES('JP','legacy',?1)",
                [serde_json::to_vec(&p).unwrap()],
            )
            .unwrap();
    }
    {
        let db = Store::open(&temp.0).unwrap();
        assert!(db.player(Region::JP, "legacy").unwrap().is_some());
        assert!(db.preset(Region::JP, "old").unwrap().is_none());
    }
    let sql = Connection::open(&temp.0).unwrap();
    let v: u32 = sql
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(v, 6);
    sql.pragma_update(None, "user_version", 100).unwrap();
    drop(sql);
    assert!(Store::open(&temp.0).is_err());
}
#[test]
fn competing_writers_cannot_reinstate_stale_head_and_failed_transaction_leaves_no_version() {
    let temp = TempDb::new();
    let src = Fixtures::default();
    let mut app = Backend::open(&temp.0).unwrap();
    app.refresh(&src, Region::JP).unwrap();
    let mut concurrent = Store::open(&temp.0).unwrap();
    let mut data = app.data(Region::JP).unwrap();
    let original = data.version.clone();
    data.version.hash = "winner".into();
    app.store.publish(&data, Some(&original)).unwrap();
    data.version.hash = "late".into();
    assert!(concurrent.publish(&data, Some(&original)).is_err());
    let winner = concurrent.version(Region::JP).unwrap().unwrap();
    assert_eq!(winner.hash, "winner");
    assert!(concurrent
        .game_at(Region::JP, &data.version)
        .unwrap()
        .is_none());
    let sql = Connection::open(&temp.0).unwrap();
    sql.execute_batch("CREATE TRIGGER fail_head BEFORE UPDATE ON public_head BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
    assert!(concurrent.publish(&data, Some(&winner)).is_err());
    assert!(concurrent
        .game_at(Region::JP, &data.version)
        .unwrap()
        .is_none());
    assert_eq!(concurrent.version(Region::JP).unwrap(), Some(winner));
}
