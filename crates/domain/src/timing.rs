use super::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Appearance {
    /// The article numbers the three standard battle sprites 1, 2 and 3.
    Ascension(u8),
    /// Atlas battleCharaId (e.g. 1100930), not a training limitCount.
    Costume(Id),
}
impl Appearance {
    /// Highest unlocked standard sprite when the chosen appearance is unknown.
    pub fn from_progress(limit_count: Option<u32>) -> Self {
        Self::Ascension(match limit_count {
            Some(1 | 2) => 2,
            Some(3 | 4) => 3,
            _ => 1,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Animation {
    pub servant: Id,
    pub np: Id,
    pub appearance: Appearance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimingSource {
    UserOverride,
    PublishedMedian,
    StarterEstimate,
    HitCountEstimate,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Timing {
    pub milliseconds: u32,
    pub source: TimingSource,
    pub provenance: &'static str,
    pub source_url: Option<&'static str>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Targeting {
    Single,
    All,
    Support,
}

pub const APPMEDIA_URL: &str = "https://appmedia.jp/fategrandorder/75154356";
const APPMEDIA_CONVENTION: &str = "AppMedia table updated 2026-12-10. Median of repeated double-speed runs per standard appearance at Fuyuki X-B on one device. Starts when the NP card disappears and ends at the first visible battlefield frame after the post-damage whiteout.";

// AppMedia reports a single value across standard battle appearances unless it lists a variant.
// Group strengthened IDs only where Atlas agrees on original NP, card, motion and hit distribution.
macro_rules! standard_appearances {
    ($(($servant:literal, [$($np:literal),+], $medians:expr)),+ $(,)?) => {
        &[$($(
            ($servant, $np, Appearance::Ascension(1), $medians[0]),
            ($servant, $np, Appearance::Ascension(2), $medians[1]),
            ($servant, $np, Appearance::Ascension(3), $medians[2]),
        )+)+]
    };
}
/// Published fast-speed animation medians in milliseconds, indexed by exact Atlas IDs and form.
pub const STARTER_TIMINGS: &[(Id, Id, Appearance, u32)] = standard_appearances![
    (201300, [201301, 201302], [7_100; 3]),       // Arash
    (700500, [700501, 700502], [9_400; 3]),       // Spartacus
    (504400, [504401], [10_600; 3]),              // Chen Gong
    (404200, [404201], [12_100; 3]),              // Habetrot
    (501200, [501201, 501202], [12_800; 3]),      // Caster Nitocris
    (1100200, [1100201, 1100202], [10_600; 3]),   // Original Edmond Dantès
    (701600, [701601, 701602], [9_700; 3]),       // Tamamo Cat
    (304000, [304001], [12_300; 3]),              // Mysterious Alter Ego Λ
    (1100900, [1100901], [13_900; 3]),            // Space Ishtar, Arts only
    (203200, [203201], [11_400, 11_400, 12_700]), // Summer Jeanne, third sprite marked @3
];
const UNMEASURED_STARTERS: &[(Id, Id, Appearance, u32)] =
    &[(1100900, 1100901, Appearance::Costume(1100930), 15_000)];

fn lookup(table: &[(Id, Id, Appearance, u32)], key: Animation) -> Option<u32> {
    table
        .iter()
        .find(|&&(s, n, a, _)| (s, n, a) == (key.servant, key.np, key.appearance))
        .map(|row| row.3)
}
pub fn animation_time(
    key: Animation,
    hits: u32,
    targeting: Targeting,
    overrides: &BTreeMap<Animation, u32>,
) -> Timing {
    if let Some(&milliseconds) = overrides.get(&key) {
        return Timing {
            milliseconds,
            source: TimingSource::UserOverride,
            provenance: "Manual duration for this appearance and NP",
            source_url: None,
        };
    }
    if let Some(milliseconds) = lookup(STARTER_TIMINGS, key) {
        return Timing {
            milliseconds,
            source: TimingSource::PublishedMedian,
            provenance: APPMEDIA_CONVENTION,
            source_url: Some(APPMEDIA_URL),
        };
    }
    if let Some(milliseconds) = lookup(UNMEASURED_STARTERS, key) {
        return Timing {
            milliseconds,
            source: TimingSource::StarterEstimate,
            provenance: "Approximate fast-mode planning budget, unmeasured",
            source_url: None,
        };
    }
    let base: u32 = match targeting {
        Targeting::Single => 6_500,
        Targeting::All => 8_000,
        Targeting::Support => 7_000,
    };
    Timing {
        milliseconds: base.saturating_add(hits.saturating_mul(500)),
        source: TimingSource::HitCountEstimate,
        provenance: "Approximate target-type base plus 500 ms per hit, unmeasured",
        source_url: None,
    }
}
