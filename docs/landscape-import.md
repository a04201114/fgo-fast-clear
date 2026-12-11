# Android landscape and local Box transfer

## Move a Box between installations

1. In the desktop app, choose the source region and import your own JSON or make a manual Box. After reviewing the summary, confirm the import.
2. Choose **匯出去識別 Box JSON** on the Box page. Move the resulting file to local storage on the destination device. A combination of inventory and training can still be distinctive. Keep this file private.
3. On Android choose **匯入去識別 Box** and use the system document picker. Review the detected region and account-independent counts. Synchronize the regional Atlas catalog if needed. Only public game data is requested from Atlas.
4. Review the changes and confirm. A replacement offers **復原** for ten seconds, subject to the current revision still matching. Rear-slot locks are reset on replacement because local copy keys can change.

The transfer schema uses `box_version: 1`, region, servants paired with experience, equipment, item counts including QP, coins, Mystic Codes and ember counts. A field carries its actual, specified, assumed or missing status. Public catalog IDs identify game objects. No account ID, nickname, profile, origin filename, source copy key, unclassified cards, request headers or login data are exported. The receiver generates new copy keys. The transfer omits preferences, quests, and saved plans. The legacy offline parser used by fixture tools has its own copy-key conventions.

## Boundaries and recovery

The UI accepts local UTF-8 JSON files up to 128 MiB. The shared Rust decoder independently bounds input and decompressed bytes at 128 MiB. Android requests a local, regular document via ACTION_OPEN_DOCUMENT without retaining a persistent URI grant. Streaming-only providers may require making a local copy first. A pending system chooser can remain visible after expiry. Its late result cannot commit. The desktop loopback receiver is a separate, explicitly started one-shot import endpoint. Android does not link it.

- S0 selects a source, S2 opens it, S3 reviews region and counts, S4 validates and previews, and S5 reports the SQLite result. A new submission requires a new native draft. The five-minute deadline starts at source acquisition. Duplicate current snapshots return the existing revision.
- E3 covers access failure, E4 expiry and E5 invalid data, catalog mismatch or write failure. Retry, switch to Chaldea or paste an existing toplogin response. Errors omit document values. No raw-response save is offered.
- S1, E1 and E2 and game-traffic capture are inapplicable. There is no traffic redirection, installed authority, game detection, VPN or foreground service. The TLS and fixed CONNECT transport tests use only synthetic loopback peers.
- Rotation changes presentation in place. A recreated WebView can rejoin an active native import and search in the same process. The UI stores enumerated view choices and numerical anchors. Killing the process clears unfinished drafts and active jobs. The last committed Box and successful search remain available. Transient UI such as open dialogs, unsaved manual selections and undo actions is not reconstructed after process loss.

## Layout and verification

The browser preview and Android share the six window modes. The desktop shell keeps its single-column layout. A dual layout needs 584 CSS pixels after insets and rail, including 24 pixels of padding and gap. Timeline columns use the measured region's 632-pixel threshold. Android uses the Wry class-extension hook in `.cargo/config.toml` for IME options. System settings can override orientation requests or input-method flags.

Run `cargo test --workspace --locked`, `cargo fmt --check` and `cargo check --workspace --locked` at the root. In `apps/desktop` run `npm ci`, `npm test` and `npm run build`. The Android workflow runs the APK verifier for signature, manifest, every native library's ELF LOAD segments and uncompressed ZIP data offsets. Development-signed artifacts use the build host's debug key. Independent hosts can produce incompatible signatures.

Browser simulations cannot establish Android provider behavior, system bar placement on hardware, accessibility or keyboard compatibility. Fold hinge positioning, tabletop mode and detailed device-specific accessibility tuning remain unverified or deferred.
