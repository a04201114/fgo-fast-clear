//! Example: cargo run -p fgo-catalog --example sync -- public.sqlite3 NA 93000001 3
use anyhow::{Context, Result};
use fgo_catalog::{quest_phase, refresh, Atlas};
use fgo_domain::Region;
use fgo_storage::Store;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut store = Store::open(args.next().context("expected a SQLite database path")?)?;
    let region: Region = args
        .next()
        .context("expected JP, NA, TW, CN or KR")?
        .parse()
        .map_err(anyhow::Error::msg)?;
    let atlas = Atlas::default();
    let state = refresh(&mut store, &atlas, region)?;
    let data = store.game(region)?.context("missing regional catalog")?;
    println!(
        "{} {:?} {} @ {}: {} servants, {} CEs, {} wars",
        region.code(),
        state,
        data.version.hash,
        data.version.timestamp,
        data.servants.len(),
        data.equips.len(),
        data.wars.len()
    );
    if let Some(q) = args.next() {
        let phase = args.next().context("expected phase number")?.parse()?;
        let snapshot = quest_phase(&store, &atlas, region, q.parse()?, phase)?;
        println!(
            "{} phase {}: {:?} enemies by wave, {} drop rows",
            snapshot.quest.name,
            phase,
            snapshot
                .stages
                .iter()
                .map(|w| w.enemies.len())
                .collect::<Vec<_>>(),
            snapshot.drops.len()
        );
    }
    Ok(())
}
