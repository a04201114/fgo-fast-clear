//! The interchange schema deliberately has no free-form strings or player/copy identifiers.
//! Public catalog IDs and per-field confidence are required to replay the same plan.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    box_version: u8,
    region: Region,
    servants: Vec<(OwnedServant, Field<u64>)>,
    equips: Vec<OwnedEquip>,
    items: Index<Field<u64>>,
    coins: Index<Field<u64>>,
    mystic_codes: Index<Field<u32>>,
    all_class_five_star_embers: Field<u64>,
}

impl Portable {
    fn from_player(p: &PlayerSnapshot) -> Self {
        Self {
            box_version: 1,
            region: p.region,
            servants: p
                .servants
                .iter()
                .map(|(k, s)| (s.clone(), p.servant_exp.get(k).cloned().unwrap_or_default()))
                .collect(),
            equips: p.equips.values().cloned().collect(),
            items: p.items.clone(),
            coins: p.coins.clone(),
            mystic_codes: p.mystic_codes.clone(),
            all_class_five_star_embers: p.all_class_five_star_embers.clone(),
        }
    }
    fn into_player(self, profile: String, origin: Origin) -> PlayerSnapshot {
        let mut p = PlayerSnapshot::new(self.region, profile, origin);
        // Fixed width keeps the BTreeMap iteration order stable on subsequent transfers.
        let width = self.servants.len().to_string().len();
        for (n, (servant, exp)) in (1..).zip(self.servants) {
            let key = format!("s{n:0width$}");
            if exp != Field::Missing {
                p.servant_exp.insert(key.clone(), exp);
            }
            p.servants.insert(key, servant);
        }
        let width = self.equips.len().to_string().len();
        for (n, ce) in (1..).zip(self.equips) {
            p.equips.insert(format!("e{n:0width$}"), ce);
        }
        p.items = self.items;
        p.coins = self.coins;
        p.mystic_codes = self.mystic_codes;
        p.all_class_five_star_embers = self.all_class_five_star_embers;
        p
    }
}

pub fn export_box(p: &PlayerSnapshot) -> Result<String> {
    let json = serde_json::to_string(&Portable::from_player(p))?;
    ensure!(json.len() <= MAX_BYTES, "Box exceeds size limit");
    Ok(json)
}
pub(super) fn import(root: Value, region: Region, profile: &str) -> Result<PlayerSnapshot> {
    let doc: Portable = serde_json::from_value(root)?;
    ensure!(
        doc.box_version == 1 && doc.region == region,
        "unsupported Box file"
    );
    Ok(doc.into_player(profile.to_owned(), Origin::Portable))
}
pub(super) fn anonymize(p: PlayerSnapshot) -> PlayerSnapshot {
    Portable::from_player(&p).into_player(p.profile, p.origin)
}
