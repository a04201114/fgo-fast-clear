# FGO Fast Clear

A local Rust backend for cataloging a Fate/Grand Order Box and planning farming runs. The simulator replays timed turns, the solver compares parties and the advisor prices upgrades against the imported Box. The Windows Tauri application exposes those operations, FGA export and one-shot local import to its frontend. See the [M3–M5 backend and IPC verification](docs/backend-m3-m5.md) for payloads, compatibility evidence, test results and simulation coverage.

## Run a preview

From the repository root, these commands fetch the NA catalog and a public Fuyuki phase, then import the included synthetic Tamamo Cat Box. The second command reuses the cached phase. Pass `-` in place of the Box path to read pasted JSON from standard input.

```powershell
cargo run -p fgo-catalog --example sync -- public.sqlite3 NA 93000001 3
cargo run -p fgo-application --example preview -- public.sqlite3 NA demo fixtures/import/public-demo-box.json 1 701602 93000001 3 2
```

The preview arguments after the database path are region, local profile, Box file, copy ID, NP ID, quest ID, phase, and wave. Optional final arguments supply total ATK and a single target's wave-specific `uniqueId`. Use `-` for calculated ATK when specifying only a target. The Rust API also accepts a specific owned CE copy and effective combat modifiers.

This synthetic Chaldea v4 Box records Tamamo Cat and Summer Jeanne at ascension 4. Both lack a current level. The commands print the level assumed for damage, the selected appearance, and the timing source. A trailing `--appearance` selects a standard sprite or an Atlas costume battle-character ID.

```powershell
cargo run -p fgo-catalog --example sync -- public.sqlite3 JP 93000001 3
cargo run -p fgo-application --example preview -- public.sqlite3 JP v4 fixtures/import/chaldea-v4-farmers.json 58 701602 93000001 3 2
cargo run -p fgo-application --example preview -- public.sqlite3 JP v4 fixtures/import/chaldea-v4-farmers.json 216 203201 93000001 3 2 --appearance ascension:1
```

To start the desktop shell on a machine with Rust, Node, and the native Tauri prerequisites, run the following from `apps/desktop`.

```powershell
npm.cmd ci
npm.cmd run tauri -- dev
```

## Repository layout

```text
Cargo.toml / Cargo.lock                 13 workspace members
crates/
  domain/                               GameData, PlayerSnapshot, QuestSnapshot,
                                        SolveRequest, BattlePlan and NP timings
  storage/migrations/                   SQLite catalog, Box history, presets and caches
  catalog/                              Regional Atlas client and sync example
  quest/                                Event and daily availability, empirical material rates
  importer/                             Offline toplogin, Chaldea v4 and manual Box imports
  simulator/                            Multiwave battle state and minimum-roll hit traces
  application/                          Backend entry points, preview/replay examples and integration tests
  local-bridge/                         One-shot HTTP or TLS import on loopback
  constraints/  solver/                  Party rules, parallel search, timing and action minimization
  advisor/  fga-export/                  Replayed upgrade proposals and FGA master-compatible output
apps/desktop/
  src/                                  React catalog interface
  src-tauri/                            Tauri 2 executable and SQLite commands
fixtures/
  import/                               Synthetic inputs and independently encoded variants
  planner/  fga/                         Replay inputs, public projections and FGA compatibility examples
  atlas/shared/                         Small synthetic exports and a three-enemy phase
  atlas/farmers/                        Public JP servant and combat-rate projections for preview tests
  atlas/{JP,NA,TW,CN,KR}/                Regional item fixture and public phase projection
```

## Data and imports

- `catalog::refresh` compares the region's `hash` and `timestamp` from `/info`. It reads `nice_servant`, `nice_equip`, `nice_mystic_code`, `nice_event`, `nice_war`, `nice_item` and `nice_trait` from `/export/{REGION}/`. It also reads `NiceClassRelation`, `NiceClassAttackRate`, `NiceAttributeRelation`, `NiceCard`, `NiceSvtGrailCost` and `NiceConstant`. Each filename ends in `.json`. Trait and constant exports are maps. The six other nice exports are arrays. [Atlas API and export index](https://api.atlasacademy.io/docs) · [Regional manifest](https://api.atlasacademy.io/info)
- SQLite publishes a complete catalog and its regional head in one transaction, after checking the remote revision again. Concurrent publishers compare against the head they started with. Player imports append immutable revisions. Presets and timing overrides are regional. The phase cache key includes the region, both revision fields, quest and phase. `catalog::refresh_phase` can replace the selected enemy hash and drop samples within a release.
- `importer::import_bytes` and `import_paste` accept UTF-8, gzip, zlib and raw DEFLATE. For TW and CN they also accept a percent-encoded or plain standard-base64 envelope. The decoder trims the envelope, percent-decodes it, trims again, decodes base64, then parses UTF-8 JSON. The input and inflated-data limits are 128 MiB.
- Toplogin imports join `cache.replaced` and `cache.updated` by primary key. Later patches fill or override individual fields. When both card rows provide `updatedAt`, the newer row determines overlapping values and location. `userSvt` and `userSvtStorage` share the same per-copy `id` space. The regional master `svtId` separates servants, CEs and unclassified cards. Shared `userSvtAppendPassiveSkill.unlockNums` supplies unlocked levels of one. `userSvtAppendPassiveSkillLv` overrides by copy and slot for 100 through 104. `userEquip` contains Mystic Codes. [Chaldea toplogin and append model](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/models/gamedata/mst_data.dart) · [Chaldea cache tables](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/models/gamedata/mst_tables.dart)
- Chaldea v4 uses `users[curUserKey]` by default. The API also accepts a user index and checks its region. It imports owned `servants[collectionNo].cur` entries, `dupServantMapping`, owned `craftEssences`, items and Mystic Codes. Chaldea stores one CE status per collection number. Its `SvtPlan` records ascension and grails. Imported current servant level stays `Missing` in SQLite. [Chaldea v4 model](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/models/userdata/userdata.dart) · [JSON field mapping](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/generated/models/userdata/userdata.g.dart)
- `Field<T>` records missing, assumed, user-specified and imported actual values. Each populated form can carry zero. Manual presets mark training defaults explicitly, including active skill level 1 and locked appends. `Backend::use_preset` opens a new player revision from a saved preset.

### Training assumptions in previews

`Backend::preview` uses the same calculation for an activated manual preset, toplogin import or Chaldea v4 import. A stored level takes precedence. When the level is missing and the servant has ascended, the preview uses the previous ascension's `limits[].lvMax`, the level required to reach that ascension. For example, Tamamo Cat at ascension 4 must have reached level 70. The fallback is level 1 when the ascension or corresponding public cap is unavailable. The assumption uses ascension alone and can underestimate additional leveling or grailing. A regular catalog refresh upgrades older cached projections with these caps even if the upstream hash is unchanged. [Atlas Tamamo Cat levels and NPs](https://api.atlasacademy.io/nice/JP/servant/701600)

Other missing inputs default to NP level 1, Fou ATK 0 and equipped CE level 1. `Preview.assumptions` names each default actually used and its value, including defaults from a manual preset. Explicit Fou ATK 0 is known. A total-ATK override of 0 produces zero base damage and bypasses the training inputs for ATK. An explicit servant level 0 or NP level 0 produces a validation error when used. Previewing an import leaves its original snapshot intact.

### Fast-speed NP animation timings

AppMedia reports medians from repeated double-speed runs per standard appearance at Fuyuki X-B, using the same device and recording environment with game data downloaded. Timing starts when the NP card disappears and ends on the first visible battlefield frame after the post-damage whiteout. These values describe that animation interval. End-of-wave and return-to-menu time fall outside it. [AppMedia measurements and method](https://appmedia.jp/fategrandorder/75154356)

| Servant | Atlas servant ID | NP IDs sharing the animation | Standard battle appearances 1 / 2 / 3 |
| --- | ---: | --- | --- |
| Arash | 201300 | 201301, 201302 | 7.1 s all |
| Spartacus | 700500 | 700501, 700502 | 9.4 s all |
| Chen Gong | 504400 | 504401 | 10.6 s all |
| Habetrot | 404200 | 404201 | 12.1 s all |
| Nitocris (Caster) | 501200 | 501201, 501202 | 12.8 s all |
| Edmond Dantès (original Avenger) | 1100200 | 1100201, 1100202 | 10.6 s all |
| Tamamo Cat | 701600 | 701601, 701602 | 9.7 s all |
| Mysterious Alter Ego Λ | 304000 | 304001 | 12.3 s all |
| Space Ishtar (Arts) | 1100900 | 1100901 | 13.9 s all |
| Jeanne d'Arc (Archer) | 203200 | 203201 | 11.4 / 11.4 / 12.7 s |

AppMedia's ten rows map to 45 exact servant, NP and standard-appearance keys. Base and strengthened IDs share the published animation result when the Atlas original NP, card, motion and hit distribution match. The normal preview returns `PublishedMedian` with AppMedia's URL and measurement convention. The lookup uses the requested NP ID and the assumed highest unlocked standard sprite. Training ascensions 0, 1–2 and 3–4 map to sprites 1, 2 and 3 respectively. Use `preview_with_appearance` or the CLI flag to specify the chosen sprite or costume. [Atlas Tamamo Cat](https://api.atlasacademy.io/nice/JP/servant/701600) · [Atlas Summer Jeanne](https://api.atlasacademy.io/nice/JP/servant/203200) · [Chaldea appearance mapping](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/models/gamedata/servant.dart)

`Store::set_timing_override(region, animation, milliseconds)` takes precedence for that exact key, including a duration of zero. Space Ishtar's Arts costume 1100930 retains a labeled 15-second starter estimate. Her Buster and Quick IDs 1100997 and 1100998 and other unlisted variants use a labeled target-type and hit-count estimate. These estimates carry no measurement URL. The source table is from JP. Regional clients look up the same IDs, and a saved manual duration is specific to its region. [Atlas Space Ishtar forms and NP cards](https://api.atlasacademy.io/nice/JP/servant/1100900)

## Quests and simulation

Event listings match active events to their wars and check quest time windows. Daily listings use war 1002, region-local calendar days, and the Atlas `weekday` or `weekdays` release conditions. Time ranges use an exclusive end. Account-dependent gates and active release overrides are marked conditional. `Backend::material_lookup` loads selected candidate phases, ranks explicit item rows and identifies unknown samples. [Public daily war](https://api.atlasacademy.io/nice/NA/war/1002) · [Weekday-bit interpretation](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/app/descriptors/cond_target_value.dart)

Material yield is the sum of `stack size × drop count ÷ runs` across matching phase-level item rows, divided by AP. It is an exact rational. A zero count with positive runs gives known zero. Zero runs or a missing item row leaves yield unknown. Zero AP and non-AP quests have a separate result. The phase totals already include enemy drops. [Atlas drop serializer](https://github.com/atlasacademy/fgo-game-data-api/blob/master/app/core/nice/enemy.py)

`simulator::simulate_np` resolves one damaging NP at overcharge 1 on a selected wave. It supports Arts, Buster, Quick, ordinary ST and AoE damage, defense-piercing damage, signed attack and defense, shared or separate damage/refund card modifiers, NP damage, effective trait power, special defense, NP gain and flat damage/cut. It can resolve guaranteed unconditional self ATK, NP damage and NP gain buffs before the hit. Callers supply other effective combat modifiers. [Atlas damage formula](https://apps.atlasacademy.io/fgo-docs/deeper/battle/damage.html)

Damage uses an exact integer product through the final floor with the regional `ATTACK_RATE_RANDOM_MIN` of 900 per mille. Each nonfinal hit takes its floored share of total damage, and the last hit receives the remainder. Every enemy retains its own HP and hit trace. Reaching zero HP counts as overkill on that hit. [Atlas hit distribution and killing-hit evidence](https://github.com/atlasacademy/fgo-docs#how-the-overkill-bug-happens)

NP gain uses `npGain.np` in ten-thousandths of a full gauge. Offensive refund uses the target's `serverMod.tdRate` in per mille. `defending_refund` uses `npGain.defence` and the attacker's `tdAttackRate`. Each hit floors the gain to hundredths of a percent before applying the overkill factor, then floors again. [Atlas attacking and defending NP formulas](https://apps.atlasacademy.io/fgo-docs/deeper/battle/np.html)

## M0–M2 verification on Windows

Verified on 2026-12-11 in Taiwan with Rust/Cargo 1.100.1, Node 22.18.0, npm 10.9.3, MSVC 14.44.35207 and Windows SDK 10.0.26100.0. From the repository root, set `$taskCache` to the directory containing your toolchain and dependency caches.

```powershell
$taskCache = Join-Path $env:LOCALAPPDATA 'fgo-fast-clear-tools'
$env:CARGO_HOME = Join-Path $taskCache 'cargo'
$env:RUSTUP_HOME = Join-Path $taskCache 'rustup'
$env:CARGO_TARGET_DIR = Join-Path $taskCache 'target'
$env:npm_config_cache = Join-Path $taskCache 'npm-cache'
$env:Path = (Join-Path $env:CARGO_HOME 'bin') + ';' + $env:Path
$env:CARGO_NET_OFFLINE = 'true'
cargo --version
cargo test --offline -p fgo-application --test backend farmer_previews
cargo test --workspace --offline
cargo fmt --check
```

For a clean installation, choose a writable `$taskCache` and set the paths above. Install the Visual Studio C++ desktop workload, Windows SDK, WebView2 runtime and Node. Download the x64 MSVC `rustup-init.exe` into `$taskCache`, then prime the caches once with network access. The existing installation already has these dependencies. [Rust installer](https://rustup.rs/) · [Windows Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#windows)

```powershell
$env:CARGO_NET_OFFLINE = 'false'
& (Join-Path $taskCache 'rustup-init.exe') -y --no-modify-path --profile minimal --default-toolchain 1.100.1 --component rustfmt
cargo fetch --locked --target x86_64-pc-windows-msvc
Push-Location apps/desktop
npm.cmd ci
Pop-Location
$env:CARGO_NET_OFFLINE = 'true'
```

The Cargo offline flag controls Rust dependency resolution. The catalog's first sync still needs network access to public Atlas. The preview can then reuse the SQLite catalog and cached quest phase offline.

| Command | Observed result |
| --- | --- |
| `cargo test --offline -p fgo-application --test backend farmer_previews` | 6 passed, 0 failed, 37 filtered |
| `cargo test` with `CARGO_NET_OFFLINE=true` | 43 passed, 0 failed, 0 ignored |
| `cargo test --workspace --offline` | The same 43 passed, 0 failed, 0 ignored |
| `cargo fmt --check` | Passed |
| `cargo check --workspace --offline` | Passed on Windows/MSVC |
| `npm.cmd run build` from `apps/desktop` | Vite compiled the React shell |
| `npm.cmd run tauri -- build --debug --no-bundle` from `apps/desktop` | Built `fgo-desktop.exe` with embedded production frontend assets |

The fixture suite uses the normal catalog, importer, persistence, quest and simulator APIs. It reopens a disk database and simulates a stored Box in every region. It exercises stale concurrent writers, a forced SQL transaction failure, old-schema migration, malformed inputs, per-copy append joins, saved timing overrides, candidate drop ranking and availability boundaries. The five `quest-93000001-3.json` files and the JP farmer servant and affinity files project public Atlas data. Every Box is synthetic. The codec fixtures were generated using Python's gzip/zlib implementations.

The six farmer tests exercise both import and manual preset activation, default training with an optional CE, exact zero values, stored snapshot preservation, old-catalog refresh, the measured timing crosswalk, appearance selection and a persisted zero-duration override. A v4 Box preview against reopened SQLite used zero source reads. These checks use public projections and fixture data offline.

One hand-calculated Arts vector starts at 1,001 ATK. The minimum total is 207. Hit weights 16/33/51 give 33, 68 and 106 damage. Enemies starting at 101, 102 and 208 HP have two, one and zero overkill hits respectively. The per-enemy refunds are 5.47%, 5.35% and 3.66%, totaling **14.48%**. Other fixed vectors cover a non-100 weight sum, Buster zero refund, the two enemy rate fields, distinct card modifiers and grouped damage buffs.

The `sync` example ran against live public Atlas data for each region with quest `93000001`, phase `3`. The table gives the complete export sizes after parsing, plus the enemy counts for that phase. [Live public NA phase](https://api.atlasacademy.io/nice/NA/quest/93000001/3)

| Region | Atlas hash | Atlas timestamp | Servants | CEs | Wars | Enemies by wave | Phase drop rows |
| --- | --- | ---: | ---: | ---: | ---: | --- | ---: |
| JP | `6e81ff` | 1796893270 | 491 | 2,724 | 250 | 1, 2 | 4 |
| NA | `3f038c` | 1796601925 | 431 | 2,143 | 204 | 1, 2 | 4 |
| TW | `f16904` | 1796797239 | 439 | 2,229 | 209 | 0, 0 | 0 |
| CN | `3c406c` | 1796899243 | 462 | 2,546 | 231 | 0, 0 | 0 |
| KR | `b017b3` | 1796915746 | 442 | 2,236 | 217 | 0, 0 | 0 |

The NA toplogin example ran against the persisted public data. Its synthetic Box resolved to 10,026 ATK and produced 24,107 damage per target and 12.70% total refund on wave 2. The JP catalog was refreshed again from the live public exports, including the level caps. The JP v4 example then ran offline without total-ATK input. Tamamo Cat used assumed level 70, 7,566 ATK, a 9.7 s median, 18,192 damage per target and 12.70% total refund. Summer Jeanne used assumed level 80 and 10,519 ATK. Her third and first appearances returned 12.7 and 11.4 s respectively, with the same 18,617 damage per target and 29.28% refund. These timing values are AppMedia's measurements. Local verification checked selection, provenance and simulation using synthetic Boxes.

## Current boundaries

- A stage with an empty enemy roster returns an unavailable-data error for simulation. Availability and drop coverage depend on the selected region and phase.
- The single-NP preview returns the damage and refund for one attack. Multi-turn replay reads supported active, passive, CE, Mystic Code and NP effects. Break bars, reserve enemies, enemy AI, overcharge-specific values and some conditional effects still limit which clears can be certified.
- The React interface handles catalog viewing. The shared Tauri handler registry also exposes the planner, advisor, FGA formats and import lifecycle. The [backend verification report](docs/backend-m3-m5.md) records the Windows executable build and the exercised IPC payloads.
