use super::*;
#[path = "../../../../crates/application/tests/support/planner.rs"]
mod fixture;
use serde_json::{json, Value};
use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
};
use tauri::{
    test::{self, MockRuntime},
    webview::InvokeRequest,
    WebviewWindow,
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn invoke(w: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
    wire(
        w,
        cmd,
        tauri::ipc::InvokeBody::Json(body),
        Default::default(),
    )
}
fn wire(
    w: &WebviewWindow<MockRuntime>,
    cmd: &str,
    body: tauri::ipc::InvokeBody,
    headers: tauri::http::HeaderMap,
) -> Result<Value, Value> {
    test::get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body,
            headers,
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}
#[test]
fn private_paste_projects_only_training_and_never_echoes_invalid_data() {
    let db = Temp(std::env::temp_dir().join(format!("fgo-private-{}.sqlite3", std::process::id())));
    {
        let mut b = Backend::open(&db.0).unwrap();
        fixture::seed(&mut b);
    }
    let app = register(test::mock_builder())
        .manage(Database(db.0.clone()))
        .build(test::mock_context(test::noop_assets()))
        .unwrap();
    let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let mut raw: Value = serde_json::from_slice(include_bytes!(
        "../../../../fixtures/import/selected-NA.json"
    ))
    .unwrap();
    let marker = "synthetic-private-value";
    raw["session"] = json!(marker);
    raw["cache"]["replaced"]["userSvt"][0]["token"] = json!(marker);
    let mut headers = tauri::http::HeaderMap::new();
    headers.insert("x-fgo-region", "NA".parse().unwrap());

    headers.insert("x-fgo-format", "toplogin".parse().unwrap());
    let begin = || invoke(&w, "begin_box", json!({"format":"toplogin"})).unwrap();
    let prepare = |v: &Value, android: bool, id: &Value| {
        let mut headers = headers.clone();
        headers.insert("x-fgo-draft", id.to_string().parse().unwrap());
        let body = if android {
            tauri::ipc::InvokeBody::Json(json!({"document": v.to_string()}))
        } else {
            tauri::ipc::InvokeBody::Raw(serde_json::to_vec(v).unwrap())
        };
        wire(&w, "prepare_box", body, headers.clone())
    };
    let id = begin();
    let mut summary = prepare(&raw, true, &id).unwrap();
    assert!(prepare(&raw, false, &id).is_err());
    invoke(&w, "discard_box", json!({"id":id})).unwrap();
    assert!(invoke(&w, "commit_box", json!({"id":id})).is_err());
    let id = begin();
    summary["id"] = id.clone();
    assert_eq!(summary, prepare(&raw, false, &id).unwrap());
    assert_eq!(
        invoke(&w, "box_status", json!({})).unwrap()["preview"],
        summary
    );
    assert_eq!(summary["servants"], 1);
    assert!(!summary.to_string().contains(marker));
    assert!(invoke(
        &w,
        "player_snapshot",
        json!({"profile":"phone","region":"NA"})
    )
    .unwrap()
    .is_null());
    invoke(&w, "commit_box", json!({"id":id})).unwrap();
    assert!(invoke(&w, "commit_box", json!({"id":id})).is_err());
    let portable = invoke(&w, "export_portable", json!({"region":"NA"})).unwrap();
    assert!(!portable.to_string().contains(marker));
    let next = invoke(&w, "begin_box", json!({"format":"portable"})).unwrap();
    let doc: Value = serde_json::from_str(portable.as_str().unwrap()).unwrap();
    let mut stage_headers = headers.clone();
    stage_headers.insert("x-fgo-draft", next.to_string().parse().unwrap());
    let meta = wire(
        &w,
        "stage_box",
        tauri::ipc::InvokeBody::Json(json!({"document":doc.to_string()})),
        stage_headers.clone(),
    )
    .unwrap();
    assert_eq!(meta["region"], "NA");
    assert_eq!(invoke(&w, "box_status", json!({})).unwrap()["meta"], meta);
    let draft = wire(
        &w,
        "prepare_box",
        tauri::ipc::InvokeBody::Json(json!({})),
        stage_headers,
    )
    .unwrap();
    assert_eq!(draft["servants"], 1);
    invoke(&w, "commit_box", json!({"id":next})).unwrap();
    let p = invoke(
        &w,
        "player_snapshot",
        json!({"profile":"phone","region":"NA"}),
    )
    .unwrap();
    assert_eq!(p["origin"], "Portable");
    assert!(!p.to_string().contains(marker));
    raw["cache"]["replaced"]["userSvt"][0]["lv"] = json!(marker);
    for android in [true, false] {
        assert!(!prepare(&raw, android, &begin())
            .unwrap_err()
            .to_string()
            .contains(marker));
    }
    drop(w);
    drop(app);
    for suffix in ["", "-wal", "-shm", "-journal"] {
        if let Ok(bytes) = fs::read(format!("{}{suffix}", db.0.display())) {
            assert!(!bytes.windows(marker.len()).any(|s| s == marker.as_bytes()));
        }
    }
}
#[test]
fn actual_registered_json_commands_open_same_database_and_replay() {
    static ID: AtomicU32 = AtomicU32::new(1);
    let db = Temp(std::env::temp_dir().join(format!(
        "fgo-ipc-{}-{}.sqlite3",
        std::process::id(),
        ID.fetch_add(1, Ordering::Relaxed)
    )));
    {
        let mut backend = Backend::open(&db.0).unwrap();
        fixture::seed(&mut backend);
    }
    let app = register(test::mock_builder())
        .manage(Database(db.0.clone()))
        .build(test::mock_context(test::noop_assets()))
        .unwrap();
    let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let call = |n: &str, v| invoke(&w, n, v).unwrap_or_else(|e| panic!("{n}: {e}"));
    assert!(call("catalog_data", json!({"region":"NA"}))["servants"]["101"].is_object());
    let listed = call("list_quests", json!({"region":"NA","now":500}));
    assert_eq!(listed["region"], "NA");
    assert_eq!(listed["reset_offset_seconds"], 0);
    assert!(listed["event"].is_array());
    let initial_prefs = call("get_preferences", json!({}));
    assert!(initial_prefs["active"].is_null());
    assert_eq!(initial_prefs["region_confirmed"], false);
    call(
        "set_preferences",
        json!({"settings":{"active":"TW","region_confirmed":true,"regions":{}}}),
    );
    let saved_prefs = call("get_preferences", json!({}));
    assert_eq!(saved_prefs["active"], "TW");
    assert_eq!(saved_prefs["region_confirmed"], true);
    assert!(call(
        "material_lookup",
        json!({"region":"NA","item":6001,"candidates":[[9001,1]]})
    )["matches"]
        .is_array());
    assert!(invoke(&w, "refresh_catalog", json!({"region":"XX"})).is_err());
    assert_eq!(
        call("catalog_status", json!({"region":"NA"}))["servants"],
        6
    );
    assert_eq!(
        call("quest_phase", json!({"region":"NA","quest":9001,"phase":1}))["stages"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        call(
            "import_box",
            json!({"request":{"selection":fixture::selection(),"bytes":fixture::BOX}})
        )
        .as_i64(),
        Some(1)
    );
    assert!(call(
        "player_snapshot",
        json!({"region":"NA","profile":"planner"})
    )["servants"]["s1"]
        .is_object());
    let context =
        json!({"region":"NA","profile":"planner","quest":9001,"phase":1,"rules":{"event_id":44}});
    let party = fixture::party();
    let script = fixture::script();
    let plan = json!({"context":context,"party":party,"script":script});
    assert!(call("preview_np",json!({"request":{"region":"NA","profile":"planner","copy":"s1","equip_copy":"e1","quest":9001,"phase":1,"wave":1,"np":1011}}))["wave"]["enemies"].is_array());
    assert_eq!(
        call(
            "check_constraints",
            json!({"region":"NA","profile":"planner","party":party,"rules":{"event_id":44}})
        )["bonuses"]["event_slots"],
        6
    );
    assert_eq!(
        call("simulate_plan", json!({"request":plan}))["zero_random"],
        true
    );
    let search = json!({"context":context,"search":{"parties":[party],"scripts":[script]}});
    assert_eq!(
        call("search_plans", json!({"request":search}))["plans"][0]["replay"]["cleared"],
        true
    );
    let history = json!({"region":"NA","profile":"planner","quest":9001,"phase":1});
    let trimmed = fgo_application::parse_autoskill("t24,#,5,#,6").unwrap();
    let logged = call(
        "search_plans",
        json!({"request":{"context":context,"search":{"parties":[party],"scripts":[trimmed]}}}),
    );
    let saved = call("saved_search", history.clone());
    assert_eq!(saved["box_revision"], 1);
    assert_eq!(saved["result"], logged);
    assert!(saved["result"]["plans"][0]["deleted"][0]["reason"].is_string());
    assert_eq!(
        call("compare_bonuses", json!({"request":search}))["six"]["bonuses"]["event_slots"],
        6
    );
    let export = call(
        "export_fga",
        json!({"request":{"plan":plan,"settings":{"name":"verified"}}}),
    );
    assert_eq!(export["file"]["battle_config_server"], "En");
    assert_eq!(export["file"]["autoskill_party"], "-1");
    let flat = call(
        "export_fga_file",
        json!({"request":{"plan":plan,"settings":{"name":"verified"}}}),
    );
    assert_eq!(flat, export["file"]);
    assert_eq!(
        call(
            "parse_fga",
            json!({"bytes":serde_json::to_vec(&flat).unwrap()})
        ),
        flat
    );
    let command = call("export_autoskill", json!({"request":plan}));
    assert_eq!(command, "4,#,5,#,6");
    assert_eq!(
        call("parse_autoskill", json!({"command":command})),
        serde_json::to_value(script).unwrap()
    );
    let mut near_party = fixture::party();
    if let fgo_domain::Unit::Owned { ce, .. } = &mut near_party.slots[0].as_mut().unwrap().unit {
        *ce = Some("e7".into());
    }
    let weak = fgo_application::parse_autoskill("a4,#,5,#,6").unwrap();
    let q = json!({"context":context,"search":{"parties":[near_party],"scripts":[weak]}});
    let near = call("search_plans", json!({"request":q}))["near"][0].clone();
    assert_eq!(near["deficit"]["kind"], "gauge");
    assert_eq!(
        call(
            "advise_upgrades",
            json!({"request":{"context":context,"candidate":near,"options":{"max_dimensions":1}}})
        )["options"][0]["replay"]["cleared"],
        true
    );
    assert_eq!(
        call("importer_availability", json!({}))["live_game_capture"],
        false
    );
    assert_eq!(call("importer_status", json!({}))["phase"], "idle");
    let start = json!({"request":{"selection":fixture::selection(),"port":0}});
    assert_eq!(call("importer_start", start.clone())["phase"], "listening");
    assert!(invoke(&w, "importer_start", start).is_err());
    assert_eq!(call("importer_stop", json!({}))["phase"], "cancelled");
    assert!(invoke(&w, "simulate_plan", json!({"region":"NA"})).is_err());
    call(
        "set_timing_override",
        json!({"region":"NA","animation":{"servant":101,"np":1011,"appearance":{"Ascension":1}},"milliseconds":7777}),
    );
    assert_eq!(
        call(
            "preview_np",
            json!({"request":{"region":"NA","profile":"planner","copy":"s1","quest":9001,"phase":1,"wave":1,"np":1011}})
        )["timing"]["milliseconds"],
        7777
    );
    call(
        "save_preset",
        json!({"region":"NA","name":"manual","input":{}}),
    );
    assert!(call(
        "use_preset",
        json!({"region":"NA","name":"manual","profile":"planner"})
    )
    .is_number());
    assert!(call("saved_search", history).is_null());
}
