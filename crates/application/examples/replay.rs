//! Replay an IPC-shaped plan against a cached regional quest and a user-selected manual Box.
use anyhow::{ensure, Context, Result};
use fgo_application::{Atlas, Backend, Format, ImportSelection, PlanInput};
use std::{env, fs, io};
fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    ensure!(
        args.len() == 3,
        "usage: replay DATABASE MANUAL_BOX.json PLAN.json"
    );
    let app = Backend::open(&args[0])?;
    let request: PlanInput = serde_json::from_slice(&fs::read(&args[2])?).context("plan JSON")?;
    app.import_selected(
        &ImportSelection {
            region: request.context.region,
            profile: request.context.profile.clone(),
            format: Format::Manual,
            user_index: None,
        },
        &fs::read(&args[1])?,
    )?;
    serde_json::to_writer_pretty(
        io::stdout(),
        &app.simulate_plan(&Atlas::default(), &request)?,
    )?;
    Ok(())
}
