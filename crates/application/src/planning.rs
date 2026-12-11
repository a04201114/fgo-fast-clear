use super::*;
pub use fgo_advisor::{Options as AdvisorOptions, Report as AdvisorReport};
pub use fgo_constraints::{Check, Rules};
pub use fgo_domain::{Id, Member, Pacing, Party, Script};
pub use fgo_fga_export::File as FgaFile;
pub use fgo_fga_export::{Export, Settings as ExportSettings};
pub fn parse_fga(bytes: &[u8]) -> Result<FgaFile> {
    fgo_fga_export::decode_file(bytes)
}
pub use fgo_importer::{decode_document, export_box, Format, ManualBox as Preset};
#[cfg(not(target_os = "android"))]
pub use fgo_local_bridge::{Availability as ImportAvailability, Bridge, Status as ImportStatus};
use fgo_simulator::Encounter;
pub use fgo_simulator::Replay;
pub use fgo_solver::{Comparison, Near, Results, Search, SearchControl};
use serde::Deserialize;
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
fn effective_rules(e: &Encounter<'_>, input: &Rules) -> Rules {
    let mut rules = input.clone();
    if rules.event_id.is_none() && rules.event_ces.is_empty() {
        rules.event_id = e
            .game
            .wars
            .get(&e.quest.quest.war_id)
            .map(|w| w.event_id)
            .filter(|id| *id != 0);
    }
    rules
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextRequest {
    pub region: Region,
    pub profile: String,
    pub quest: Id,
    pub phase: u32,
    #[serde(default)]
    pub rules: Rules,
    #[serde(default)]
    pub pacing: Pacing,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanInput {
    pub context: ContextRequest,
    pub party: Party,
    pub script: Script,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchInput {
    pub context: ContextRequest,
    #[serde(default)]
    pub search: Search,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdviceInput {
    pub context: ContextRequest,
    pub candidate: Near,
    #[serde(default)]
    pub options: AdvisorOptions,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportInput {
    pub plan: PlanInput,
    pub settings: ExportSettings,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportSelection {
    pub region: Region,
    pub profile: String,
    pub format: Format,
    pub user_index: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportInput {
    pub selection: ImportSelection,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg(not(target_os = "android"))]
pub struct StartInput {
    pub selection: ImportSelection,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub tls: bool,
}
impl Backend {
    fn encounter<T>(
        &self,
        s: &impl PublicSource,
        q: &ContextRequest,
        f: impl FnOnce(&Encounter<'_>, i64) -> Result<T>,
    ) -> Result<T> {
        let g = self.data(q.region)?;
        ensure!(
            self.store.has_current_projection(q.region, &g.version)?,
            "refresh_catalog to load regional planning fields"
        );
        let (revision, p) = self
            .store
            .latest_player(q.region, &q.profile)?
            .context("regional Box not imported")?;
        let phase = self.phase(s, q.region, q.quest, q.phase)?;
        ensure!(phase.version == g.version, "catalog changed, retry");
        let overrides = self.store.timing_overrides(q.region)?;
        f(
            &Encounter {
                game: &g,
                player: &p,
                quest: &phase,
                timings: &overrides,
                pacing: &q.pacing,
                face_damage: q.rules.face_damage,
            },
            revision,
        )
    }
    pub fn check_party(&self, r: Region, profile: &str, p: &Party, rules: &Rules) -> Result<Check> {
        let g = self.data(r)?;
        ensure!(
            self.store.has_current_projection(r, &g.version)?,
            "refresh_catalog to load regional planning fields"
        );
        let player = self.store.player(r, profile)?.context("unknown Box")?;
        fgo_constraints::check(&g, &player, p, rules)
    }
    pub fn simulate_plan(&self, s: &impl PublicSource, q: &PlanInput) -> Result<Replay> {
        self.encounter(s, &q.context, |e, _| {
            let c = fgo_constraints::check(
                e.game,
                e.player,
                &q.party,
                &effective_rules(e, &q.context.rules),
            )?;
            ensure!(c.violations.is_empty(), "{}", c.violations.join(", "));
            ensure!(
                fgo_constraints::allows(&q.context.rules, &q.script),
                "action constraints violated"
            );
            fgo_simulator::replay(e, &q.party, &q.script)
        })
    }
    pub fn search_plans(&self, s: &impl PublicSource, q: &SearchInput) -> Result<Results> {
        self.encounter(s, &q.context, |e, revision| {
            let result = fgo_solver::solve(e, &q.search, &effective_rules(e, &q.context.rules))?;
            #[derive(Serialize)]
            struct Record<'a> {
                box_revision: i64,
                catalog: &'a Version,
                request: &'a SearchInput,
                result: &'a Results,
            }
            q.search.control.check()?;
            self.store.save_search(
                revision,
                q.context.quest,
                q.context.phase,
                &Record {
                    box_revision: revision,
                    catalog: &e.game.version,
                    request: q,
                    result: &result,
                },
            )?;
            Ok(result)
        })
    }
    pub fn saved_search(
        &self,
        region: Region,
        profile: &str,
        quest: Id,
        phase: u32,
    ) -> Result<Option<serde_json::Value>> {
        self.store.saved_search(region, profile, quest, phase)
    }
    pub fn compare_bonuses(&self, s: &impl PublicSource, q: &SearchInput) -> Result<Comparison> {
        self.encounter(s, &q.context, |e, _| {
            fgo_solver::compare(e, &q.search, &effective_rules(e, &q.context.rules))
        })
    }
    pub fn advise_upgrades(&self, s: &impl PublicSource, q: &AdviceInput) -> Result<AdvisorReport> {
        self.encounter(s, &q.context, |e, _| {
            let mut phases = self.store.cached_phases(e.game.region, &e.game.version)?;
            for &(id, n) in &q.options.material_phases {
                if !phases.iter().any(|p| p.quest.id == id && p.phase == n) {
                    phases.push(self.phase(s, q.context.region, id, n)?);
                }
            }
            fgo_advisor::advise(
                e,
                &q.candidate,
                &effective_rules(e, &q.context.rules),
                &q.options,
                &phases,
            )
        })
    }
    pub fn export_fga(&self, s: &impl PublicSource, q: &ExportInput) -> Result<Export> {
        let out = self.simulate_plan(s, &q.plan)?;
        ensure!(
            fgo_solver::accepted(&out, &q.plan.context.rules),
            "plan did not clear under requested rules"
        );
        let mut settings = q.settings.clone();
        settings.mlb |= q.plan.context.rules.support_mlb;
        let mut result = fgo_fga_export::export(
            q.plan.context.region,
            &q.plan.script,
            settings,
            out.evidence,
        )?;
        for m in q.plan.party.slots.iter().flatten() {
            if let fgo_domain::Unit::Support { servant, ce } = &m.unit {
                let mut notes = vec![format!(
                    "Support servant {} (NP {})",
                    servant.card.id,
                    servant
                        .np_level
                        .value()
                        .map_or_else(|| "unknown".into(), ToString::to_string)
                )];
                if let Some(ce) = ce {
                    notes.push(format!("CE {}", ce.id));
                    result.file.support_pref_ce_mlb |= ce.limit_count.value() == Some(&4);
                }
                if result.file.support_pref_servant_list.is_empty() {
                    notes.push("select or configure the matching FGA support image".into());
                }
                if !result.file.autoskill_notes.is_empty() {
                    result.file.autoskill_notes.push('\n');
                }
                result.file.autoskill_notes.push_str(&notes.join(", "));
            }
        }
        Ok(result)
    }
    pub fn import_selected(&self, q: &ImportSelection, bytes: &[u8]) -> Result<i64> {
        let snapshot = self.project_box(q, bytes)?;
        self.store.import_player(&snapshot, || true)
    }
    pub fn project_box(&self, q: &ImportSelection, bytes: &[u8]) -> Result<PlayerSnapshot> {
        let game = self.data(q.region)?;
        fgo_importer::selected(bytes, q.format, &game, &q.profile, q.user_index)
    }
}
pub fn parse_autoskill(command: &str) -> Result<Script> {
    fgo_fga_export::parse(command)
}
#[cfg(not(target_os = "android"))]
pub fn import_availability() -> Result<ImportAvailability> {
    fgo_local_bridge::availability()
}
#[cfg(not(target_os = "android"))]
pub fn start_importer(bridge: &mut Bridge, db: PathBuf, input: StartInput) -> Result<ImportStatus> {
    Backend::open(&db)?.data(input.selection.region)?;
    ensure!(
        !input.selection.profile.trim().is_empty(),
        "choose a local profile"
    );
    bridge.start_guarded(input.port, input.tls, move |bytes, valid| {
        let b = Backend::open(db)?;
        let snapshot = b.project_box(&input.selection, bytes)?;
        b.store.import_player(&snapshot, valid)
    })
}
