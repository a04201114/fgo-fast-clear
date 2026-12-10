//! Import an offline Box and preview one NP with an existing regional catalog.
use anyhow::{bail, ensure, Context, Result};
use fgo_application::{Atlas, Backend, PreviewRequest, Region};
use fgo_domain::Appearance;
use std::{
    fs,
    io::{self, Read},
};

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let appearance = if let Some(index) = args.iter().position(|arg| arg == "--appearance") {
        ensure!(
            index + 2 == args.len(),
            "expected a final --appearance ascension:1..3 or costume:ID"
        );
        let (kind, id) = args[index + 1]
            .split_once(':')
            .context("expected ascension:1..3 or costume:ID")?;
        let sprite = match kind {
            "ascension" => {
                let stage = id.parse()?;
                ensure!(
                    (1..=3).contains(&stage),
                    "standard battle appearance must be 1 through 3"
                );
                Appearance::Ascension(stage)
            }
            "costume" => Appearance::Costume(id.parse()?),
            _ => bail!("expected ascension:1..3 or costume:ID"),
        };
        args.truncate(index);
        Some(sprite)
    } else {
        None
    };
    ensure!((9..=11).contains(&args.len()),
        "usage: preview DB REGION PROFILE BOX_FILE_OR_- COPY NP_ID QUEST_ID PHASE WAVE [TOTAL_ATK_OR_-] [TARGET_ID] [--appearance ascension:1..3|costume:ID]");
    let region: Region = args[1].parse().map_err(anyhow::Error::msg)?;
    let app = Backend::open(&args[0])?;
    let bytes = if args[3] == "-" {
        let mut bytes = Vec::new();
        io::stdin().lock().read_to_end(&mut bytes)?;
        bytes
    } else {
        fs::read(&args[3]).context("reading offline Box file")?
    };
    app.import(region, &args[2], &bytes, None)?;
    let result = app.preview_with_appearance(
        &Atlas::default(),
        PreviewRequest {
            region,
            profile: &args[2],
            copy: &args[4],
            equip_copy: None,
            np: args[5].parse()?,
            quest: args[6].parse()?,
            phase: args[7].parse()?,
            wave: args[8].parse()?,
            attack_override: args
                .get(9)
                .filter(|v| v.as_str() != "-")
                .map(|v| v.parse())
                .transpose()?,
            target: args.get(10).map(|v| v.parse()).transpose()?,
            effects: Default::default(),
            defenses: Default::default(),
        },
        appearance,
    )?;
    println!("ATK {:?}, NP level {:?}", result.attack, result.np_level);
    for assumption in &result.assumptions {
        println!("Assumed {:?} {}", assumption.input, assumption.value);
    }
    println!(
        "Appearance {:?}, NP animation {} ms ({:?}). {}",
        result.appearance,
        result.timing.milliseconds,
        result.timing.source,
        result.timing.provenance
    );
    if let Some(url) = result.timing.source_url {
        println!("{url}");
    }
    for enemy in &result.wave.enemies {
        println!(
            "Enemy {}: {} damage, {} HP remaining",
            enemy.id, enemy.total_damage, enemy.hp_remaining
        );
        for (i, hit) in enemy.hits.iter().enumerate() {
            println!(
                "  Hit {}: {} -> {} HP, {} damage, overkill {}, refund {}.{:02}%",
                i + 1,
                hit.hp_before,
                hit.hp_after,
                hit.damage,
                hit.overkill,
                hit.refund / 100,
                hit.refund % 100
            );
        }
    }
    println!(
        "Wave clear {}. Total refund {}.{:02}%.",
        result.wave.cleared,
        result.wave.refund / 100,
        result.wave.refund % 100
    );
    Ok(())
}
