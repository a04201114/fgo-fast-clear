use crate::support::*;
use fgo_application::{Backend, PreviewRequest, TrainingAssumption, TrainingInput::*};
use fgo_catalog::Refresh;
use fgo_domain::*;
use fgo_storage::Store;
use rusqlite::Connection;

fn farmer_source() -> Fixtures {
    let mut source = Fixtures::default();
    for name in [
        "nice_servant",
        "NiceClassAttackRate",
        "NiceClassRelation",
        "NiceAttributeRelation",
    ] {
        let data = std::fs::read(fixture(&format!("atlas/farmers/{name}.json"))).unwrap();
        source
            .overrides
            .insert(format!("/export/JP/{name}.json"), data);
    }
    source
}

fn request<'a>(profile: &'a str, copy: &'a str, np: Id) -> PreviewRequest<'a> {
    PreviewRequest {
        region: Region::JP,
        profile,
        copy,
        np,
        quest: 93000001,
        phase: 3,
        wave: 2,
        equip_copy: None,
        target: None,
        attack_override: None,
        effects: Default::default(),
        defenses: Default::default(),
    }
}

fn setup() -> (Backend, Fixtures) {
    let mut app = Backend {
        store: Store::memory().unwrap(),
    };
    let src = farmer_source();
    app.refresh(&src, Region::JP).unwrap();
    (app, src)
}

#[test]
fn published_timings_match_exact_card_rank_and_standard_appearance() {
    let rows: &[(Id, &[Id], [u32; 3])] = &[
        (201300, &[201301, 201302], [7100; 3]),
        (700500, &[700501, 700502], [9400; 3]),
        (504400, &[504401], [10600; 3]),
        (404200, &[404201], [12100; 3]),
        (501200, &[501201, 501202], [12800; 3]),
        (1100200, &[1100201, 1100202], [10600; 3]),
        (701600, &[701601, 701602], [9700; 3]),
        (304000, &[304001], [12300; 3]),
        (1100900, &[1100901], [13900; 3]),
        (203200, &[203201], [11400, 11400, 12700]),
    ];
    let overrides = Default::default();
    for &(servant, ids, medians) in rows {
        for &np in ids {
            for (index, ms) in medians.into_iter().enumerate() {
                let key = Animation {
                    servant,
                    np,
                    appearance: Appearance::Ascension(index as u8 + 1),
                };
                let timing = animation_time(key, 3, Targeting::All, &overrides);
                assert_eq!(
                    (timing.source, timing.milliseconds),
                    (TimingSource::PublishedMedian, ms),
                    "{key:?}"
                );
                assert_eq!(timing.source_url, Some(APPMEDIA_URL));
                assert!(timing.provenance.contains("Median"));
            }
        }
    }
    for np in [1100997, 1100998] {
        let key = Animation {
            servant: 1100900,
            np,
            appearance: Appearance::Ascension(3),
        };
        let result = animation_time(key, 3, Targeting::All, &overrides);
        assert_eq!(result.source, TimingSource::HitCountEstimate);
        assert_eq!(result.source_url, None);
    }
    assert_eq!(
        [None, Some(0), Some(1), Some(2), Some(3), Some(4)].map(Appearance::from_progress),
        [1, 1, 2, 2, 3, 3].map(Appearance::Ascension)
    );
}

#[test]
fn stored_v4_missing_level_uses_ascension_floor_and_measured_upgraded_np_offline() {
    let temp = TempDb::new();
    let src = farmer_source();
    let snapshot;
    {
        let mut app = Backend::open(&temp.0).unwrap();
        app.refresh(&src, Region::JP).unwrap();
        app.import(
            Region::JP,
            "v4",
            &import_fixture("chaldea-v4-farmers.json"),
            None,
        )
        .unwrap();
        app.phase(&src, Region::JP, 93000001, 3).unwrap();
        snapshot = app.store.player(Region::JP, "v4").unwrap().unwrap();
        assert_eq!(snapshot.servants["58"].card.level, Field::Missing);
        assert_eq!(snapshot.servants["58"].fou_atk, Field::UserSpecified(0));
    }
    let app = Backend::open(&temp.0).unwrap();
    let offline = Fixtures::default();
    let preview = app.preview(&offline, request("v4", "58", 701602)).unwrap();
    assert_eq!(
        preview.assumptions,
        [TrainingAssumption {
            input: ServantLevel,
            value: 70
        }]
    );
    assert_eq!(preview.attack, Field::Assumed(7566));
    assert_eq!(preview.np_level, Field::UserSpecified(1));
    assert_eq!(preview.appearance, Field::Assumed(Appearance::Ascension(3)));
    assert_eq!(
        (preview.timing.source, preview.timing.milliseconds),
        (TimingSource::PublishedMedian, 9700)
    );
    assert_eq!(preview.timing.source_url, Some(APPMEDIA_URL));
    assert_eq!(
        preview
            .wave
            .enemies
            .iter()
            .map(|e| e.total_damage)
            .collect::<Vec<_>>(),
        [18192, 18192]
    );

    let key = Animation {
        servant: 701600,
        np: 701602,
        appearance: Appearance::Ascension(3),
    };
    app.store
        .set_timing_override(Region::NA, key, 4200)
        .unwrap();
    assert_eq!(
        app.preview(&offline, request("v4", "58", 701602))
            .unwrap()
            .timing
            .source,
        TimingSource::PublishedMedian
    );
    app.store.set_timing_override(Region::JP, key, 0).unwrap();
    drop(app);
    let app = Backend::open(&temp.0).unwrap();
    let custom = app.preview(&offline, request("v4", "58", 701602)).unwrap();
    assert_eq!(
        (
            custom.timing.source,
            custom.timing.milliseconds,
            custom.timing.source_url
        ),
        (TimingSource::UserOverride, 0, None)
    );
    let original = app.preview(&offline, request("v4", "58", 701601)).unwrap();
    assert_eq!(
        (original.timing.source, original.timing.milliseconds),
        (TimingSource::PublishedMedian, 9700)
    );
    assert_eq!(original.wave.enemies[0].total_damage, 13644);
    assert_eq!(app.store.player(Region::JP, "v4").unwrap(), Some(snapshot));
    assert!(offline.calls.borrow().is_empty());
}

#[test]
fn selected_battle_appearance_changes_jeanne_median_without_changing_training() {
    let (app, src) = setup();
    app.import(
        Region::JP,
        "v4",
        &import_fixture("chaldea-v4-farmers.json"),
        None,
    )
    .unwrap();
    let req = || request("v4", "216", 203201);
    let default = app.preview(&src, req()).unwrap();
    assert_eq!(default.attack, Field::Assumed(10519));
    assert_eq!(
        default.assumptions,
        [TrainingAssumption {
            input: ServantLevel,
            value: 80
        }]
    );
    assert_eq!(default.wave.enemies[0].total_damage, 18617);
    assert_eq!(
        (default.timing.source, default.timing.milliseconds),
        (TimingSource::PublishedMedian, 12700)
    );
    for stage in [1, 2] {
        let sprite = Appearance::Ascension(stage);
        let selected = app
            .preview_with_appearance(&src, req(), Some(sprite))
            .unwrap();
        assert_eq!(selected.appearance, Field::UserSpecified(sprite));
        assert_eq!(
            (selected.timing.source, selected.timing.milliseconds),
            (TimingSource::PublishedMedian, 11400)
        );
        assert_eq!(selected.wave, default.wave);
    }
    // No indexed timing for this mock costume. The selected NP has four AoE hits.
    let costume = app
        .preview_with_appearance(&src, req(), Some(Appearance::Costume(987654)))
        .unwrap();
    assert_eq!(
        (costume.timing.source, costume.timing.milliseconds),
        (TimingSource::HitCountEstimate, 10000)
    );
    assert_eq!(costume.timing.source_url, None);
}

#[test]
fn manual_preset_previews_omitted_servant_and_ce_training() {
    let (app, src) = setup();
    let input = serde_json::from_value(serde_json::json!({
        "servants":[{"id":701600,"copy":"cat"}],
        "equips":[{"id":900,"copy":"ce"}]
    }))
    .unwrap();
    app.preset(Region::JP, "starter", &input).unwrap();
    app.use_preset(Region::JP, "starter", "player").unwrap();
    let result = app
        .preview(
            &src,
            PreviewRequest {
                equip_copy: Some("ce"),
                ..request("player", "cat", 701601)
            },
        )
        .unwrap();
    assert_eq!(
        result.assumptions,
        [
            TrainingAssumption {
                input: ServantLevel,
                value: 1
            },
            TrainingAssumption {
                input: FouAtk,
                value: 0
            },
            TrainingAssumption {
                input: CraftEssenceLevel,
                value: 1
            },
            TrainingAssumption {
                input: NpLevel,
                value: 1
            },
        ]
    );
    assert_eq!(result.attack, Field::Assumed(1604));
    assert_eq!(result.np_level, Field::Assumed(1));
    assert_eq!(result.appearance, Field::Assumed(Appearance::Ascension(1)));
    assert_eq!(result.timing.source, TimingSource::PublishedMedian);
    assert!(result.wave.cleared);
    let advanced = serde_json::from_value(serde_json::json!({
        "servants":[{"id":701600,"copy":"cat","ascension":4,"fou_atk":0,"np_level":1}]
    }))
    .unwrap();
    app.preset(Region::JP, "advanced", &advanced).unwrap();
    app.use_preset(Region::JP, "advanced", "player").unwrap();
    let result = app.preview(&src, request("player", "cat", 701601)).unwrap();
    assert_eq!(result.attack, Field::Assumed(7566));
    assert_eq!(
        result.assumptions,
        [TrainingAssumption {
            input: ServantLevel,
            value: 70
        }]
    );
}

#[test]
fn partial_toplogin_defaults_only_consumed_missing_values_and_preserves_actual_zero() {
    let (app, src) = setup();
    let bytes=br#"{"cache":{"replaced":{"userSvt":[{"id":11,"svtId":701600,"adjustAtk":0},{"id":12,"svtId":900}]}}}"#;
    app.import(Region::JP, "partial", bytes, None).unwrap();
    let req = || PreviewRequest {
        equip_copy: Some("12"),
        ..request("partial", "11", 701601)
    };
    let before = app.store.player(Region::JP, "partial").unwrap().unwrap();
    let result = app.preview(&src, req()).unwrap();
    assert_eq!(result.attack, Field::Assumed(1604));
    assert_eq!(
        result.assumptions,
        [
            TrainingAssumption {
                input: ServantLevel,
                value: 1
            },
            TrainingAssumption {
                input: CraftEssenceLevel,
                value: 1
            },
            TrainingAssumption {
                input: NpLevel,
                value: 1
            },
        ]
    );
    assert_eq!(before.servants["11"].fou_atk, Field::Actual(0));
    assert_eq!(before.equips["12"].level, Field::Missing);
    let zero = app
        .preview(
            &src,
            PreviewRequest {
                attack_override: Some(0),
                ..req()
            },
        )
        .unwrap();
    assert_eq!(zero.attack, Field::UserSpecified(0));
    assert_eq!(
        zero.assumptions,
        [TrainingAssumption {
            input: NpLevel,
            value: 1
        }]
    );
    assert_eq!(zero.wave.enemies[0].total_damage, 0);
    assert_eq!(
        app.store.player(Region::JP, "partial").unwrap(),
        Some(before)
    );

    for (field, message) in [
        ("lv", "invalid level zero"),
        ("treasureDeviceLv1", "NP level must be 1 through 5"),
    ] {
        let data = serde_json::json!({"cache":{"replaced":{"userSvt":[{"id":11,"svtId":701600,field:0}]}}});
        app.import(
            Region::JP,
            "invalid",
            &serde_json::to_vec(&data).unwrap(),
            None,
        )
        .unwrap();
        let result = app.preview(&src, request("invalid", "11", 701601));
        assert!(result.err().unwrap().to_string().contains(message));
    }
}

#[test]
fn old_catalog_with_same_atlas_hash_refreshes_caps_and_preserves_the_box() {
    let db = TempDb::new();
    let src = farmer_source();
    let original;
    let player;
    {
        let mut app = Backend::open(&db.0).unwrap();
        app.refresh(&src, Region::JP).unwrap();
        app.import(
            Region::JP,
            "old",
            &import_fixture("chaldea-v4-farmers.json"),
            None,
        )
        .unwrap();
        original = app.data(Region::JP).unwrap();
        player = app.store.player(Region::JP, "old").unwrap();
    }
    {
        let sql = Connection::open(&db.0).unwrap();
        let mut legacy = serde_json::to_value(&original).unwrap();
        for servant in legacy["servants"].as_object_mut().unwrap().values_mut() {
            servant.as_object_mut().unwrap().remove("limits");
        }
        sql.execute(
            "UPDATE public_data SET data=?1,projection=1",
            [serde_json::to_vec(&legacy).unwrap()],
        )
        .unwrap();
    }
    let mut app = Backend::open(&db.0).unwrap();
    assert_eq!(
        app.preview(&src, request("old", "58", 701602))
            .unwrap()
            .attack,
        Field::Assumed(1504)
    );
    assert_eq!(app.refresh(&src, Region::JP).unwrap(), Refresh::Updated);
    assert_eq!(app.refresh(&src, Region::JP).unwrap(), Refresh::Unchanged);
    assert_eq!(app.data(Region::JP).unwrap().version, original.version);
    assert_eq!(
        app.preview(&src, request("old", "58", 701602))
            .unwrap()
            .attack,
        Field::Assumed(7566)
    );
    assert_eq!(app.store.player(Region::JP, "old").unwrap(), player);
}
