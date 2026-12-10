//! Shared offline source for normal application calls and native Tauri invoke tests.
use fgo_application::{Backend, Format, ImportSelection, Member, Party, Region};
use fgo_catalog::PublicSource;
use fgo_domain::{Action, Script, Turn, Unit};
use std::io::{Cursor, Read};

pub const BOX: &[u8] = include_bytes!("../../../../fixtures/planner/box.json");
pub struct Source;
impl PublicSource for Source {
    fn open(&self, path: &str) -> anyhow::Result<Box<dyn Read + '_>> {
        let bytes: &[u8] = match path.rsplit('/').next().unwrap() {
            "info" => include_bytes!("../../../../fixtures/atlas/info.json"),
            "nice_servant.json" => include_bytes!("../../../../fixtures/planner/nice_servant.json"),
            "nice_equip.json" => include_bytes!("../../../../fixtures/planner/nice_equip.json"),
            "nice_mystic_code.json" => {
                include_bytes!("../../../../fixtures/planner/nice_mystic_code.json")
            }
            "nice_event.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/nice_event.json")
            }
            "nice_war.json" => include_bytes!("../../../../fixtures/atlas/shared/nice_war.json"),
            "nice_item.json" => include_bytes!("../../../../fixtures/atlas/NA/nice_item.json"),
            "nice_trait.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/nice_trait.json")
            }
            "NiceConstant.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/NiceConstant.json")
            }
            "NiceCard.json" => include_bytes!("../../../../fixtures/atlas/shared/NiceCard.json"),
            "NiceSvtGrailCost.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/NiceSvtGrailCost.json")
            }
            "NiceClassRelation.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/NiceClassRelation.json")
            }
            "NiceClassAttackRate.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/NiceClassAttackRate.json")
            }
            "NiceAttributeRelation.json" => {
                include_bytes!("../../../../fixtures/atlas/shared/NiceAttributeRelation.json")
            }
            "1" if path.contains("/9001/") => {
                let mut q: serde_json::Value = serde_json::from_slice(include_bytes!(
                    "../../../../fixtures/atlas/shared/quest-9001-1.json"
                ))?;
                let mut s = q["stages"][0].clone();
                for e in s["enemies"].as_array_mut().unwrap() {
                    e["hp"] = 100.into();
                }
                q["stages"] = (1..=3)
                    .map(|wave| {
                        let mut s = s.clone();
                        s["wave"] = wave.into();
                        s
                    })
                    .collect();
                return Ok(Box::new(Cursor::new(serde_json::to_vec(&q)?)));
            }
            _ => anyhow::bail!("unexpected fixture path {path}"),
        };
        Ok(Box::new(Cursor::new(bytes)))
    }
}
pub fn selection() -> ImportSelection {
    ImportSelection {
        region: Region::NA,
        profile: "planner".into(),
        format: Format::Manual,
        user_index: None,
    }
}
pub fn seed(app: &mut Backend) {
    app.refresh(&Source, Region::NA).unwrap();
    app.import_selected(&selection(), BOX).unwrap();
    app.phase(&Source, Region::NA, 9001, 1).unwrap();
}
pub fn member(n: usize) -> Member {
    Member {
        unit: Unit::Owned {
            copy: format!("s{n}"),
            ce: Some(format!("e{n}")),
        },
        np: (100 + n as u32) * 10 + 1,
        skill_ids: [None; 3],
        appearance: None,
    }
}
pub fn party() -> Party {
    Party {
        slots: std::array::from_fn(|i| Some(member(i + 1))),
        mystic_code: Some(20),
    }
}
pub fn script() -> Script {
    Script {
        turns: (1..=3)
            .map(|n| Turn {
                wave: n,
                actions: vec![Action::Np { seat: n as u8 }],
            })
            .collect(),
    }
}
