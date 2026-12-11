//! SQLite persistence. A complete catalog becomes visible at a single commit.
use anyhow::{ensure, Context, Result};
use fgo_domain::{
    Animation, Appearance, GameData, Id, Origin, PlayerSnapshot, QuestSnapshot, Region, Version,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::de::DeserializeOwned;
use std::{path::Path, time::Duration};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_catalog_and_box.sql"),
    include_str!("../migrations/002_presets_and_phases.sql"),
    include_str!("../migrations/003_animation_overrides.sql"),
    include_str!("../migrations/004_catalog_projection.sql"),
    include_str!("../migrations/005_saved_search.sql"),
    include_str!("../migrations/006_phone_preferences.sql"),
];
const CATALOG_PROJECTION: u32 = 6;

pub struct Store {
    db: Connection,
}

fn decode<T: DeserializeOwned>(bytes: Option<Vec<u8>>) -> Result<Option<T>> {
    bytes
        .map(|v| serde_json::from_slice(&v))
        .transpose()
        .context("decoding stored data")
}
fn current(db: &Connection, region: Region) -> Result<Option<Version>> {
    Ok(db
        .query_row(
            "SELECT hash,stamp FROM public_head WHERE region=?1",
            [region.code()],
            |r| {
                Ok(Version {
                    hash: r.get(0)?,
                    timestamp: r.get(1)?,
                })
            },
        )
        .optional()?)
}
impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }
    fn initialize(mut db: Connection) -> Result<Self> {
        db.busy_timeout(Duration::from_secs(10))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: usize = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            version <= MIGRATIONS.len(),
            "database schema {version} is newer than this application"
        );
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", index + 1)?;
        }
        tx.commit()?;
        Ok(Self { db })
    }
    pub fn version(&self, region: Region) -> Result<Option<Version>> {
        current(&self.db, region)
    }
    /// A new local projection can need public fields even when Atlas has the same revision.
    pub fn has_current_projection(&self, region: Region, version: &Version) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM public_data WHERE region=?1 AND hash=?2 AND stamp=?3 AND projection>=?4)",
            params![region.code(),version.hash,version.timestamp,CATALOG_PROJECTION],
            |row| row.get(0),
        )?)
    }

    /// The comparison prevents a slow refresh from overwriting a concurrent refresh.
    pub fn publish(&mut self, data: &GameData, expected: Option<&Version>) -> Result<()> {
        let bytes = serde_json::to_vec(data)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let head = current(&tx, data.region)?;
        ensure!(
            head.as_ref() == expected || head.as_ref() == Some(&data.version),
            "regional catalog changed concurrently; retry refresh"
        );
        tx.execute(
            "INSERT INTO public_data(region,hash,stamp,data,projection) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(region,hash,stamp) DO UPDATE SET data=excluded.data, projection=excluded.projection
             WHERE public_data.projection < excluded.projection",
            params![
                data.region.code(),
                data.version.hash,
                data.version.timestamp,
                bytes,
                CATALOG_PROJECTION
            ],
        )?;
        if head.as_ref() != Some(&data.version) {
            tx.execute(
                "INSERT INTO public_head(region,hash,stamp) VALUES(?1,?2,?3)
                    ON CONFLICT(region) DO UPDATE SET hash=excluded.hash, stamp=excluded.stamp",
                params![
                    data.region.code(),
                    data.version.hash,
                    data.version.timestamp
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn game(&self, region: Region) -> Result<Option<GameData>> {
        decode(
            self.db
                .query_row(
                    "SELECT d.data FROM public_head h JOIN public_data d USING(region,hash,stamp)
                                 WHERE h.region=?1",
                    [region.code()],
                    |r| r.get(0),
                )
                .optional()?,
        )
    }
    pub fn game_at(&self, region: Region, v: &Version) -> Result<Option<GameData>> {
        decode(
            self.db
                .query_row(
                    "SELECT data FROM public_data WHERE region=?1 AND hash=?2 AND stamp=?3",
                    params![region.code(), v.hash, v.timestamp],
                    |r| r.get(0),
                )
                .optional()?,
        )
    }
    pub fn save_player(&self, snapshot: &PlayerSnapshot) -> Result<i64> {
        ensure!(
            !snapshot.profile.trim().is_empty(),
            "a local profile name is required"
        );
        self.db.execute(
            "INSERT INTO player_snapshots(region,profile,data) VALUES(?1,?2,?3)",
            params![
                snapshot.region.code(),
                snapshot.profile,
                serde_json::to_vec(snapshot)?
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }
    pub fn phone_preferences<T: DeserializeOwned>(&self) -> Result<Option<T>> {
        decode(
            self.db
                .query_row("SELECT data FROM phone_preferences WHERE id=1", [], |r| {
                    r.get(0)
                })
                .optional()?,
        )
    }
    pub fn set_phone_preferences(&self, value: &impl serde::Serialize) -> Result<()> {
        self.db.execute("INSERT INTO phone_preferences(id,data) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data", [serde_json::to_vec(value)?])?;
        Ok(())
    }
    pub fn player(&self, region: Region, profile: &str) -> Result<Option<PlayerSnapshot>> {
        Ok(self
            .latest_player(region, profile)?
            .map(|(_, player)| player))
    }
    pub fn save_player_if_current(
        &self,
        snapshot: &PlayerSnapshot,
        expected: Option<i64>,
    ) -> Result<i64> {
        self.commit_import(snapshot, Some(expected), || true)
    }
    pub fn import_player(
        &self,
        snapshot: &PlayerSnapshot,
        valid: impl Fn() -> bool,
    ) -> Result<i64> {
        self.commit_import(snapshot, None, valid)
    }
    pub fn commit_import(
        &self,
        snapshot: &PlayerSnapshot,
        expected: Option<Option<i64>>,
        valid: impl Fn() -> bool,
    ) -> Result<i64> {
        let transaction = rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let revision: Option<i64> = self.db.query_row(
            "SELECT max(revision) FROM player_snapshots WHERE region=?1 AND profile=?2",
            params![snapshot.region.code(), snapshot.profile],
            |row| row.get(0),
        )?;
        ensure!(
            expected.is_none_or(|r| revision == r),
            "Box changed; reopen import preview"
        );
        ensure!(valid(), "import stopped");
        if let Some(rev) = revision {
            if self.player(snapshot.region, &snapshot.profile)?.as_ref() == Some(snapshot) {
                return Ok(rev);
            }
        }
        let revision = self.save_player(snapshot)?;
        ensure!(valid(), "import stopped");
        transaction.commit()?;
        Ok(revision)
    }
    pub fn latest_player(
        &self,
        region: Region,
        profile: &str,
    ) -> Result<Option<(i64, PlayerSnapshot)>> {
        let row = self.db.query_row("SELECT revision,data FROM player_snapshots WHERE region=?1 AND profile=?2 ORDER BY revision DESC LIMIT 1",
            params![region.code(), profile], |r| Ok((r.get::<_,i64>(0)?, r.get::<_, Vec<u8>>(1)?))).optional()?;
        row.map(|(revision, bytes)| Ok((revision, serde_json::from_slice(&bytes)?)))
            .transpose()
    }
    pub fn save_search(
        &self,
        revision: i64,
        quest: Id,
        phase: u32,
        record: &impl serde::Serialize,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO saved_search(box_revision,quest,phase,data) VALUES(?1,?2,?3,?4)
                         ON CONFLICT(box_revision,quest,phase) DO UPDATE SET data=excluded.data",
            params![revision, quest, phase, serde_json::to_vec(record)?],
        )?;
        Ok(())
    }
    pub fn saved_search(
        &self,
        region: Region,
        profile: &str,
        quest: Id,
        phase: u32,
    ) -> Result<Option<serde_json::Value>> {
        decode(self.db.query_row("SELECT data FROM saved_search WHERE quest=?1 AND phase=?2 AND box_revision=(
            SELECT revision FROM player_snapshots WHERE region=?3 AND profile=?4 ORDER BY revision DESC LIMIT 1)",
            params![quest,phase,region.code(),profile], |row| row.get(0)).optional()?)
    }
    pub fn player_at(
        &self,
        region: Region,
        profile: &str,
        revision: i64,
    ) -> Result<Option<PlayerSnapshot>> {
        decode(self.db.query_row("SELECT data FROM player_snapshots WHERE region=?1 AND profile=?2 AND revision=?3",
            params![region.code(),profile,revision],|r|r.get(0)).optional()?)
    }
    pub fn save_preset(&self, name: &str, preset: &PlayerSnapshot) -> Result<()> {
        ensure!(
            preset.origin == Origin::Manual && !name.trim().is_empty(),
            "expected a named manual Box preset"
        );
        self.db.execute(
            "INSERT INTO presets(region,name,data) VALUES(?1,?2,?3)
                         ON CONFLICT(region,name) DO UPDATE SET data=excluded.data",
            params![preset.region.code(), name, serde_json::to_vec(preset)?],
        )?;
        Ok(())
    }
    pub fn preset(&self, region: Region, name: &str) -> Result<Option<PlayerSnapshot>> {
        decode(
            self.db
                .query_row(
                    "SELECT data FROM presets WHERE region=?1 AND name=?2",
                    params![region.code(), name],
                    |r| r.get(0),
                )
                .optional()?,
        )
    }
    pub fn save_phase(&self, phase: &QuestSnapshot) -> Result<()> {
        self.db.execute("INSERT INTO phase_cache(region,hash,stamp,quest,phase,data) VALUES(?1,?2,?3,?4,?5,?6)
                         ON CONFLICT(region,hash,stamp,quest,phase) DO UPDATE SET data=excluded.data",
            params![phase.region.code(),phase.version.hash,phase.version.timestamp,phase.quest.id,phase.phase,serde_json::to_vec(phase)?])?;
        Ok(())
    }
    pub fn phase(
        &self,
        region: Region,
        version: &Version,
        quest: Id,
        phase: u32,
    ) -> Result<Option<QuestSnapshot>> {
        decode(self.db.query_row("SELECT data FROM phase_cache WHERE region=?1 AND hash=?2 AND stamp=?3 AND quest=?4 AND phase=?5",
            params![region.code(),version.hash,version.timestamp,quest,phase],|r|r.get(0)).optional()?)
    }
    pub fn cached_phases(&self, region: Region, version: &Version) -> Result<Vec<QuestSnapshot>> {
        let mut query=self.db.prepare("SELECT data FROM phase_cache WHERE region=?1 AND hash=?2 AND stamp=?3 ORDER BY quest,phase")?;
        let rows = query.query_map(
            params![region.code(), version.hash, version.timestamp],
            |r| r.get::<_, Vec<u8>>(0),
        )?;
        rows.map(|r| Ok(serde_json::from_slice(&r?)?)).collect()
    }
    pub fn set_timing_override(
        &self,
        region: Region,
        key: Animation,
        milliseconds: u32,
    ) -> Result<()> {
        let (costume, appearance) = match key.appearance {
            Appearance::Ascension(stage) => (false, u32::from(stage)),
            Appearance::Costume(id) => (true, id),
        };
        self.db.execute(
            "INSERT INTO animation_overrides(region,servant,np,costume,appearance,milliseconds)
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(region,servant,np,costume,appearance)
             DO UPDATE SET milliseconds=excluded.milliseconds",
            params![
                region.code(),
                key.servant,
                key.np,
                costume,
                appearance,
                milliseconds
            ],
        )?;
        Ok(())
    }
    pub fn timing_overrides(
        &self,
        region: Region,
    ) -> Result<std::collections::BTreeMap<Animation, u32>> {
        let mut query=self.db.prepare("SELECT servant,np,costume,appearance,milliseconds FROM animation_overrides WHERE region=?1")?;
        let rows = query.query_map([region.code()], |row| {
            let appearance = if row.get(2)? {
                Appearance::Costume(row.get(3)?)
            } else {
                Appearance::Ascension(row.get(3)?)
            };
            Ok((
                Animation {
                    servant: row.get(0)?,
                    np: row.get(1)?,
                    appearance,
                },
                row.get(4)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
