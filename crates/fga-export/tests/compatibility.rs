use fgo_domain::*;
use fgo_fga_export::*;
#[test]
fn imported_public_export_matches_master_command_grammar() {
    let bytes = include_bytes!("../../../fixtures/fga/issue-1469.fga");
    let original: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(original.as_object().unwrap().len(), 14);
    let file = decode_file(bytes).unwrap();
    let script = parse(&file.autoskill_cmd).unwrap();
    assert_eq!(script.turns.len(), 3);
    assert_eq!(encode(&script).unwrap(), "ab2c2dfgi25,#,5,#,5");
    assert_eq!(file.support_pref_ce_list, ["Bella Lisa.png"]);
    assert!(file.support_pref_ce_mlb);
    assert_eq!(file.autoskill_party, "5");
    assert_eq!(file.card_priority, original["card_priority"]);
}
#[test]
fn flat_golden_has_exact_types_server_priority_and_risk() {
    let s = "a(2[Ch2A])j1x31t24,#,bM5,#,i[Ch3C]n16";
    let script = parse(s).unwrap();
    let out = export(
        Region::NA,
        &script,
        Settings {
            name: "Three waves".into(),
            support_servants: vec!["Caster.png".into()],
            support_ces: vec!["Bella Lisa.png".into()],
            mlb: true,
        },
        Evidence {
            face_cards: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let json = serde_json::to_value(out.file).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../fixtures/fga/three-wave.fga")).unwrap();
    assert_eq!(json, expected);
    assert_eq!(json["card_priority"].as_str().unwrap().lines().count(), 3);
    assert!(json["shuffle_cards_wave"].is_i64());
    assert!(json["raid_delay_seconds"].is_string() && json["autoskill_party"].is_string());
    for bad in [
        r#"{"shuffle_cards_wave":3.0}"#,
        r#"{"shuffle_cards_wave":"3"}"#,
        r#"{"shuffle_cards_wave":2147483648}"#,
        r#"{"autoskill_party":-1}"#,
        r#"{"raid_delay_seconds":3}"#,
        r#"{"support_pref_ce_mlb":1}"#,
    ] {
        assert!(decode_file(bad.as_bytes()).is_err(), "{bad}");
    }
}
#[test]
fn all_five_servers_and_command_round_trip() {
    for c in [
        "a1b2c3d7e8fMg[Ch2A]h[Ch2B]i[Ch3A]",
        "a(1[Ch3B]M)b[Ch3C]j1k2l3x31t1t2t3n0456",
        "o3n14,n25,#,0,,#,",
    ] {
        assert_eq!(encode(&parse(c).unwrap()).unwrap(), c);
    }
    for bad in [
        "a[Ch4A]", "a(1", "x34", "t0", "n3", "a[]", "a[Ch2A", "a(2?)", "z",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    for (r, code) in Region::ALL.into_iter().zip(["Jp", "En", "Tw", "Cn", "Kr"]) {
        assert_eq!(
            export(
                r,
                &parse("4").unwrap(),
                Default::default(),
                Default::default()
            )
            .unwrap()
            .file
            .battle_config_server,
            code
        );
    }
}
