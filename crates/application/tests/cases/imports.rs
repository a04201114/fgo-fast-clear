use crate::support::*;
use fgo_domain::*;
use fgo_importer::*;
use serde_json::{json, Value};

#[test]
fn v4_decodes_raw_deflate_and_compressed_tw_envelope() {
    for (r, source, encoded) in [
        (Region::NA, "chaldea-v4.json", "chaldea-v4.deflate"),
        (Region::TW, "chaldea-v4.urlb64.txt", "chaldea-v4.urlb64.gz"),
    ] {
        let (app, _) = ready(r);
        let game = app.data(r).unwrap();
        let plain = import_bytes(&import_fixture(source), &game, "box", None).unwrap();
        let packed = import_bytes(&import_fixture(encoded), &game, "box", None).unwrap();
        assert_eq!(plain, packed);
    }
}
#[test]
fn versioned_rows_keep_newer_location_and_region_markers_are_checked() {
    let (app, _) = ready(Region::NA);
    let game = app.data(Region::NA).unwrap();
    let mut v = json!({"cache":{"replaced":{"globalUser":[],"userSvt":[{"id":1,"svtId":"101","lv":3,"updatedAt":"200"}]},
        "updated":{"userSvtStorage":[{"id":"1","lv":1,"limitCount":"2","updatedAt":150}]}}});
    let s = import_paste(&v.to_string(), &game, "box", None).unwrap();
    assert_eq!(s.servants["1"].card.level, Field::Actual(3));
    assert_eq!(
        s.servants["1"].card.location,
        Field::Actual(Location::Inventory)
    );
    assert_eq!(s.servants["1"].card.limit_count, Field::Actual(2));
    let (tw, _) = ready(Region::TW);
    assert!(import_paste(&v.to_string(), &tw.data(Region::TW).unwrap(), "box", None).is_err());
    v["cache"]["replaced"]
        .as_object_mut()
        .unwrap()
        .remove("globalUser");
    v["cache"]["replaced"]["userGame"] = json!([{"rkchannel":"1000"}]);
    assert!(import_paste(&v.to_string(), &tw.data(Region::TW).unwrap(), "box", None).is_ok());
    assert!(import_paste(&v.to_string(), &game, "box", None).is_err());
}

#[test]
fn toplogin_merges_partial_records_and_storage_by_master_id() {
    let (app, _) = ready(Region::NA);
    let game = app.data(Region::NA).unwrap();
    let p = import_bytes(&import_fixture("toplogin.json"), &game, "box", None).unwrap();
    assert_eq!(
        (p.servants.len(), p.equips.len(), p.unclassified.len()),
        (2, 2, 1)
    );
    let s = &p.servants["9000000001"];
    assert_eq!(s.card.id, 101);
    assert_eq!(s.card.level, Field::Actual(2));
    assert_eq!(
        s.skills,
        [Field::Actual(0), Field::Actual(6), Field::Missing]
    );
    assert_eq!(s.fou_atk, Field::Actual(0));
    assert_eq!(s.np_level, Field::Actual(1));
    assert_eq!(s.appends, [7, 1, 8, 1, 9].map(Field::Actual));
    let twin = &p.servants["42"];
    assert_eq!(twin.card.id, s.card.id);
    assert_eq!(twin.appends, [1, 1, 1, 1, 0].map(Field::Actual));
    assert_eq!(twin.card.level, Field::Actual(4));
    assert_eq!(twin.card.location, Field::Actual(Location::Storage));
    assert_eq!(twin.np_level, Field::Missing);
    assert_eq!(p.equips["43"].location, Field::Actual(Location::Inventory));
    assert_eq!(p.equips["44"].location, Field::Actual(Location::Storage));
    assert_eq!(p.equips["44"].limit_count, Field::Actual(4));
    assert_eq!(p.unclassified["45"].id, 9701200);
    assert_eq!(p.items[&6001], Field::Actual(0));
    assert_eq!(p.mystic_codes[&1], Field::Actual(3));
}
#[test]
fn independently_encoded_plain_gzip_zlib_and_raw_deflate_agree() {
    let (app, _) = ready(Region::JP);
    let game = app.data(Region::JP).unwrap();
    let expected = import_bytes(&import_fixture("toplogin.json"), &game, "fixture", None).unwrap();
    for name in ["toplogin.deflate", "toplogin.json.gz", "toplogin.zlib"] {
        assert_eq!(
            import_bytes(&import_fixture(name), &game, "fixture", None).unwrap(),
            expected,
            "{name}"
        );
    }
}
#[test]
fn pasted_tw_and_cn_percent_encoded_base64_trim_in_order() {
    for r in [Region::TW, Region::CN] {
        let (app, _) = ready(r);
        let game = app.data(r).unwrap();
        let expected = import_bytes(&import_fixture("toplogin.json"), &game, "box", None).unwrap();
        let wrapped = String::from_utf8(import_fixture("toplogin.urlb64.txt")).unwrap();
        assert_eq!(
            import_paste(&wrapped, &game, "box", None).unwrap(),
            expected
        );
        assert_eq!(expected.region, r);
    }
}
#[test]
fn partial_append_arrays_and_absent_tables_keep_their_meaning() {
    let (app, _) = ready(Region::JP);
    let game = app.data(Region::JP).unwrap();
    let mut doc = json!({"cache":{"replaced":{"userSvt":[{"id":1,"svtId":101}],
        "userSvtAppendPassiveSkillLv":[{"userSvtId":1,"appendPassiveSkillNums":[101,103]}]},
        "updated":{"userSvtAppendPassiveSkillLv":[{"userSvtId":"1","appendPassiveSkillLvs":["5",0]}]}}});
    let read = |v: &Value| import_paste(&v.to_string(), &game, "box", None);
    assert_eq!(
        read(&doc).unwrap().servants["1"].appends,
        [
            Field::Missing,
            Field::Actual(5),
            Field::Missing,
            Field::Actual(0),
            Field::Missing
        ]
    );
    doc["cache"]["replaced"]["userSvtAppendPassiveSkill"] = json!([]);
    assert_eq!(
        read(&doc).unwrap().servants["1"].appends,
        [0, 5, 0, 0, 0].map(Field::Actual)
    );
    doc["cache"]["updated"]["userSvtAppendPassiveSkillLv"][0]["appendPassiveSkillLvs"] = json!([1]);
    assert!(read(&doc).is_err());
}
#[test]
fn v4_selects_current_user_resolves_duplicates_and_ignores_plans() {
    let (app, _) = ready(Region::NA);
    let game = app.data(Region::NA).unwrap();
    let p = import_bytes(&import_fixture("chaldea-v4.json"), &game, "v4", None).unwrap();
    assert_eq!(p.origin, Origin::ChaldeaV4);
    assert_eq!(p.servants.len(), 2);
    assert_eq!(p.equips.len(), 1);
    assert_eq!(p.servants["7"].card.id, 101);
    assert_eq!(p.servants["10000701"].card.id, 101);
    assert_eq!(p.servants["7"].np_level, Field::UserSpecified(2));
    assert_eq!(p.servants["10000701"].np_level, Field::UserSpecified(1));
    assert_eq!(p.servants["7"].card.level, Field::Missing);
    assert_eq!(p.servants["7"].fou_atk, Field::UserSpecified(1000));
    assert_eq!(
        p.servants["7"].appends,
        [0, 2, 3, 4, 5].map(Field::UserSpecified)
    );
    assert_eq!(p.servants["10000701"].appends[1], Field::Missing);
    assert_eq!(p.equips["8"].id, 900);
    assert_eq!(p.equips["8"].level, Field::UserSpecified(3));
    assert_eq!(p.items[&6001], Field::UserSpecified(0));
    assert!(import_bytes(&import_fixture("chaldea-v4.json"), &game, "v4", Some(0)).is_err());
    let (jp, _) = ready(Region::JP);
    assert_eq!(
        import_bytes(
            &import_fixture("chaldea-v4.json"),
            &jp.data(Region::JP).unwrap(),
            "v4",
            Some(0)
        )
        .unwrap()
        .servants
        .len(),
        0
    );
}
#[test]
fn v4_wrapped_tw_backup_and_malformed_inputs() {
    let (app, _) = ready(Region::TW);
    let game = app.data(Region::TW).unwrap();
    let encoded = String::from_utf8(import_fixture("chaldea-v4.urlb64.txt")).unwrap();
    assert_eq!(
        import_paste(&encoded, &game, "box", None)
            .unwrap()
            .servants
            .len(),
        2
    );
    for data in [
        b"garbage".as_slice(),
        b"{",
        b"{\"version\":3,\"users\":[]}",
        b"{\"cache\":{}}",
        &[0x1f, 0x8b, 0, 0],
    ] {
        assert!(import_bytes(data, &game, "box", None).is_err());
    }
}
#[test]
fn manual_assumptions_explicit_zero_and_preset_round_trip() {
    let (app, _) = ready(Region::KR);
    let input: ManualBox = serde_json::from_slice(&import_fixture("manual.json")).unwrap();
    let p = app.preset(Region::KR, "starter", &input).unwrap();
    let s = &p.servants["manual-a"];
    assert_eq!(s.np_level, Field::Assumed(1));
    assert_eq!(s.fou_atk, Field::UserSpecified(0));
    assert_eq!(s.appends[0], Field::UserSpecified(0));
    assert_eq!(s.appends[1], Field::Assumed(0));
    assert_eq!(s.skills[1], Field::UserSpecified(3));
    assert_eq!(p.equips["manual-ce"].limit_count, Field::Assumed(0));
    assert_eq!(app.store.preset(Region::KR, "starter").unwrap(), Some(p));
    assert!(app.store.preset(Region::JP, "starter").unwrap().is_none());
}
#[test]
fn chaldea_2_6_2_synthetic_export_handles_new_fields_nulls_and_uncatalogued_entries() {
    let (app, _) = ready(Region::TW);
    let game = app.data(Region::TW).unwrap();
    let doc = serde_json::json!({
        "version": 4,
        "appVer": "2.6.2",
        "curUserKey": 0,
        "users": [
            {
                "id": "synthetic-u0",
                "name": "synthetic-name-0",
                "isGirl": false,
                "region": "tw",
                "dupServantMapping": {},
                "servants": {
                    "0": { "cur": { "favorite": false, "ascension": 0 } },
                    "7": {
                        "cur": {
                            "favorite": true,
                            "ascension": 4,
                            "skills": [10, 10, 10],
                            "appendSkills": [0, 10, 0, 0, 0],
                            "grail": 2,
                            "fouAtk5": 5,
                            "fouAtk": 50,
                            "fouAtk3": 20,
                            "npLv": 3
                        }
                    },
                    "488": {
                        "cur": {
                            "favorite": true,
                            "ascension": 4,
                            "skills": [1, 1, 1],
                            "appendSkills": [0, 0, 0, 0, 0],
                            "grail": 0,
                            "fouAtk5": 0,
                            "fouAtk": 0,
                            "fouAtk3": 0,
                            "npLv": 0
                        }
                    },
                    "9": { "cur": null }
                },
                "craftEssences": {
                    "8": { "status": 2, "lv": 0, "limitCount": 4 },
                    "2733": { "status": 2, "lv": 1, "limitCount": 0 },
                    "9": { "status": null }
                },
                "items": { "6001": 12, "9999": null },
                "mysticCodes": { "1": 10, "20": 0 }
            },
            {
                "id": "synthetic-u1",
                "name": "synthetic-name-1",
                "region": "tw",
                "servants": {
                    "7": {
                        "cur": {
                            "favorite": true,
                            "ascension": 4,
                            "skills": [9, 9, 9],
                            "appendSkills": [0, 0, 0, 0, 0],
                            "grail": 0,
                            "fouAtk5": null,
                            "fouAtk": 0,
                            "fouAtk3": 20,
                            "npLv": 0
                        }
                    }
                },
                "craftEssences": null,
                "items": { "6001": 1 },
                "mysticCodes": null
            }
        ]
    });
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend_from_slice(&serde_json::to_vec(&doc).unwrap());
    let p0 = fgo_importer::selected(
        &bytes,
        fgo_importer::Format::Chaldea,
        &game,
        "phone",
        Some(0),
    )
    .unwrap();
    assert_eq!(p0.region, Region::TW);
    assert_eq!(p0.servants.len(), 1);
    assert_eq!(p0.equips.len(), 1);
    assert_eq!(p0.mystic_codes.len(), 1);
    assert_eq!(p0.mystic_codes[&1], Field::UserSpecified(10));
    let s0 = p0.servants.values().next().unwrap();
    assert_eq!(s0.fou_atk, Field::UserSpecified(2500));
    assert_eq!(s0.np_level, Field::UserSpecified(3));
    let ce0 = p0.equips.values().next().unwrap();
    assert_eq!(ce0.level, Field::Missing);
    assert_eq!(ce0.limit_count, Field::UserSpecified(4));

    let p1 = fgo_importer::selected(
        &bytes,
        fgo_importer::Format::Chaldea,
        &game,
        "phone",
        Some(1),
    )
    .unwrap();
    assert_eq!(p1.servants.len(), 1);
    assert_eq!(
        p1.servants.values().next().unwrap().np_level,
        Field::Missing
    );
}
#[test]
fn conflicting_copy_master_ids_and_duplicate_manual_ids_are_errors() {
    let (app, _) = ready(Region::NA);
    let game = app.data(Region::NA).unwrap();
    let bad = json!({"cache":{"replaced":{"userSvt":[{"id":1,"svtId":101}]},"updated":{"userSvt":[{"id":"1","svtId":900}]}}});
    assert!(import_paste(&bad.to_string(), &game, "box", None).is_err());
    let mut input: ManualBox = serde_json::from_slice(&import_fixture("manual.json")).unwrap();
    input.equips[0].copy = input.servants[0].copy.clone();
    assert!(manual_box(&input, &game, "box").is_err());
}
