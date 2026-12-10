use anyhow::{bail, Context, Result};
use fgo_application::Backend;
use fgo_catalog::PublicSource;
use fgo_domain::*;
use fgo_storage::Store;
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fs,
    io::{Cursor, Read},
    path::PathBuf,
};

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}
pub fn import_fixture(name: &str) -> Vec<u8> {
    fs::read(fixture(&format!("import/{name}"))).unwrap()
}

#[derive(Default)]
pub struct Fixtures {
    pub calls: RefCell<Vec<String>>,
    pub overrides: BTreeMap<String, Vec<u8>>,
    pub info: RefCell<VecDeque<Vec<u8>>>,
}
impl PublicSource for Fixtures {
    fn open(&self, path: &str) -> Result<Box<dyn Read + '_>> {
        self.calls.borrow_mut().push(path.into());
        if path == "/info" {
            if let Some(value) = self.info.borrow_mut().pop_front() {
                return Ok(Box::new(Cursor::new(value)));
            }
        }
        if let Some(data) = self.overrides.get(path) {
            return Ok(Box::new(Cursor::new(data)));
        }
        let parts: Vec<_> = path.trim_start_matches('/').split('/').collect();
        let (region, file) = match &parts[..] {
            ["info"] => return Ok(Box::new(fs::File::open(fixture("atlas/info.json"))?)),
            ["export", r, f] => (*r, (*f).to_owned()),
            ["nice", r, "quest", id, phase] => (*r, format!("quest-{id}-{phase}.json")),
            _ => bail!("unexpected Atlas path {path}"),
        };
        let region_specific = fixture(&format!("atlas/{region}/{file}"));
        let file = if region_specific.exists() {
            region_specific
        } else {
            fixture(&format!("atlas/shared/{file}"))
        };
        Ok(Box::new(
            fs::File::open(file).with_context(|| path.to_owned())?,
        ))
    }
}
impl Fixtures {
    pub fn set_version(&mut self, r: Region, hash: &str, time: i64) {
        let mut doc: serde_json::Value =
            serde_json::from_reader(fs::File::open(fixture("atlas/info.json")).unwrap()).unwrap();
        doc[r.code()] = serde_json::json!({"hash":hash,"timestamp":time});
        self.overrides
            .insert("/info".into(), serde_json::to_vec(&doc).unwrap());
    }
}
pub fn ready(r: Region) -> (Backend, Fixtures) {
    let mut app = Backend {
        store: Store::memory().unwrap(),
    };
    let source = Fixtures::default();
    app.refresh(&source, r).unwrap();
    (app, source)
}
pub fn battle() -> (GameData, QuestSnapshot) {
    let (app, source) = ready(Region::NA);
    (
        app.data(Region::NA).unwrap(),
        app.phase(&source, Region::NA, 9001, 1).unwrap(),
    )
}
pub struct TempDb(pub PathBuf);
impl TempDb {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!(
            "fgo-fast-clear-{}-{t}-{n}.sqlite3",
            std::process::id()
        )))
    }
}
impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
