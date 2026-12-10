# FGO 最快通關計算器 M3–M5 後端驗收

2026-12-11 在 Windows x64 完成。Rust 工作區包含 13 個 crate，桌面使用 Tauri 2.13.0。下列結果涵蓋本機 Rust 程式、SQLite、HTTP/TLS 和 Tauri 命令。前端畫面由另一項工作接手。

## 驗收結果

| 項目 | 實際結果 |
| --- | --- |
| `cargo fmt --check` | 通過 |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 通過，0 警告 |
| `cargo check --workspace --offline` | 通過 |
| `cargo test --workspace --offline` | **74 passed，0 failed，0 ignored** |
| `cargo build -p fgo-desktop --offline --features custom-protocol` | 通過，建置輸出與[工作區內的 Windows 執行檔](../target/debug/fgo-desktop.exe) 經 SHA-256 核對相符 |
| 工具鏈 | rustc 1.100.1、cargo 1.100.1、clippy 0.1.100、MSVC |

交付的桌面程式為 26,929,152 位元組，SHA-256 為 `780f6b63f1d716075db74245a526725ea4b9b3c8b0a8a44ffc10db10f6c78bc5`。

| 測試標的 | Passed | 驗證內容 |
| --- | ---: | --- |
| `fgo-application / backend` | 43 | 原 M0–M2 的同步、資料庫遷移、五服匯入、圖鑑、傷害、回收與時間 |
| `fgo-application / planning` | 23 | 多波和跨回合狀態、隊列、御主與換人、技能分支、實際圖鑑、經濟條件、窮舉對照、比較、升級及扣料 |
| `fgo-application / selected_import` | 4 | 五服本機檔案與實際 loopback 上傳、失敗回復、重啟與本機 TLS 憑證 |
| `fgo-fga-export / compatibility` | 3 | 已公開的 FGA 戰鬥設定、完整 golden、嚴格 JSON 型別、五服及指令 round-trip |
| `fgo-desktop / ipc_tests` | 1 | 共用桌面註冊表經 Tauri MockRuntime 的 `InvokeRequest` 實際解碼、回傳、寫入及重新開啟 SQLite |

## 可重現的公開關卡

從專案根目錄執行。第一個命令讀取 Atlas 公開資料。第二個命令使用同一資料庫、附帶的手動 Box 及 IPC 格式的計畫。資料已快取後，整個重播可離線執行。

```powershell
cargo run -p fgo-catalog --example sync -- public.sqlite3 NA 93000001 3
cargo run --offline -p fgo-application --example replay -- public.sqlite3 fixtures/planner/public-box.json fixtures/planner/public-plan.json
```

NA 冬木關卡 `93000001/3` 使用泳裝貞德、NP1、Lv90、ATK Fou 1000、滿破萬華鏡和第三外觀。W1 對 1 敵打出 21,788，回收 14.64%。W2 使用 1 畫令咒，兩敵各 21,788，合計回收 29.28%。輸出為 `cleared=true`、`zero_random=true`、最低亂數 900‰、12 hit、0 補刀、0 假設、0 不確定項。兩次寶具動畫各 12.7 秒，和預設點擊及過場參數合計 **46.5 秒**，換算 **77.42 場／小時**。每場消耗令咒，場數為耗時換算值。本輪未量測遊戲裝置的完整周回時間。[NA 公開關卡](https://api.atlasacademy.io/nice/NA/quest/93000001/3) · [AppMedia 寶具動畫量測](https://appmedia.jp/fategrandorder/75154356)

下表為本機重新同步的公開圖鑑和同一關卡。台、中、韓服本次回傳的兩波敵列均為空，模擬會回報缺少敵人資料。[Atlas 公開版本清單](https://api.atlasacademy.io/info)

| 服別 | Atlas hash / timestamp | 從者 / CE / War | 每波敵數 | 掉落列 |
| --- | --- | ---: | --- | ---: |
| JP | `6e81ff / 1796893270` | 491 / 2,724 / 250 | 1、2 | 4 |
| NA | `3f038c / 1796601925` | 431 / 2,143 / 204 | 1、2 | 4 |
| TW | `f16904 / 1796797239` | 439 / 2,229 / 209 | 0、0 | 0 |
| CN | `3c406c / 1796899243` | 462 / 2,546 / 231 | 0、0 | 0 |
| KR | `de0f53 / 1796928346` | 442 / 2,236 / 217 | 0、0 | 0 |

## Simulator、Constraints 與 Solver

`domain` 保存六個位置、自有或助戰副本、技能／寶具 ID、外觀與有序的波、回合、動作。`simulator::replay` 從同服版號的 Box、圖鑑與 Phase 還原初始狀態。使用現有整數傷害、回收與各敵 Overkill hit 判定。重播輸出每個動作的前排 NP、耗時、敵 HP、逐 hit 明細，以及最終六個位置的技能冷卻、效果次數與期限。

- 同波可有數回合。目標取當下存活位置；選寶具時先檢查全隊 NP，防止用同回合較早出手的寶具替未滿的寶具補選卡資格。清波後尚未施放的攻擊在記錄中標示 `skipped`，沒有動畫、扣 NP 或命中。
- 類型包括二／三選一、複合目標、型態變更、御主技能與 Order Change。換人保留各副本的裝備、蓄力、冷卻與效果，後排的期限暫停。公開技能投影覆蓋 Melusine 的寶具型態變化和 Kukulkan 的星數條件。另有四波及跨回合回歸。[Melusine](https://api.atlasacademy.io/nice/JP/servant/304800) · [Kukulkan](https://api.atlasacademy.io/nice/JP/servant/2501100)
- `constraints` 檢查活動禮裝格數 0–6、指定禮裝或活動 ID、絆的固定值或千分比、QP 千分比、最多三個相對後排位置鎖定、御主 Cost、指定助戰從者／禮裝／滿破、自有副本重複、禁換人及 0–3 畫令咒。Cost 排除助戰與其 CE；援用好友專有效果時讀取圖鑑的 `followerVals`。有任務背景的命令可從 War 推得活動 ID，單獨查隊伍時由呼叫者指定。
- Stage 1 可由 Box 和助戰清單產生隊伍，亦接受位置候選與指定隊伍。先以持有的活動禮裝、不同副本及鎖位限制縮小組合，再用 Rayon 檢查骨架與 NP 上界。上界允許全部 hit Overkill，並放寬充能的目標與冷卻。有未處理的充能機制時保留候選進入重播。
- Stage 2 完整重播候選。Stage 3 逐動作試刪，每次均重播並檢查通關、風險與時間。每筆 `deleted` 保存回合、當時動作索引、內容及刪除理由。SQLite schema 5 以 Box 修訂、關卡與 Phase 保存最近一次搜尋的請求、Atlas 修訂及完整回傳。切換 Box 修訂後 `saved_search` 會回傳空值，避免沿用舊的養成條件。
- Top N 使用耗時、零隨機證據、加成數、隊形及腳本穩定排序。小型窮舉的 4 個隊形得到 6 個解，與 1、2、4 個 Rayon 執行緒的腳本、排序和毫秒數一致。另一測試用三波回收不足案例比對啟用／關閉剪枝的實際 NP 缺口。
- `compare_bonuses` 分別選正好六格及五格。帶實測式時間覆寫的回歸中，六格 23.8 秒、151.26 場／小時，五格 16.8 秒、214.29 場／小時。比較值為五格減六格，即 −7 秒、約 +63.03 場／小時。缺少合格方案時該側為 `null`。時間覆寫、已發表中位數及未量測動畫估值會標示來源；整場點擊、過場與載入由 `pacing` 控制。

穩過模式排除已知戰鬥不確定性和補刀；採用預設練度的結果會列在 `evidence.assumptions`。只有 0.9 倍、所有波已清、至少一筆 NP hit、無補刀、無假設及無不確定項時才給 `zero_random`。補刀模式須明示單張普通卡傷害，會標出依賴張數。未抽出的手牌、敵方 AI、斷血條、增援、複雜條件與部分寶具／技能超出目前模型；可辨識的不支援效果會回報錯誤或不確定項。超充或寶具連鎖使用 OC1 效果值並揭露限制。搜尋受隊伍、骨架節點、每隊重播節點、回合、前置動作數上限影響；觸發節點或隊伍預算時查看 `stats.budget_reached`。

## Advisor 與素材

`advisor` 首先重播 `search_plans.near` 的實際腳本並核對缺口，再對參與隊伍的自有副本嘗試主動技、開放或提高附加技、等級、靈基及聖杯，通過重播才輸出。附加技涵蓋初始 NP、職階攻擊適性、技能再裝填。推薦順序優先無傳承結晶，繼而比較聖杯、硬幣、結晶、升級數、QP 和素材。效果成立與庫存是否足夠分開記錄。預設最多搜尋兩個升級維度、5,000 次探測，超出預算見 `truncated`。

- 讀取所選服的強化、靈基與聖杯配方及 QP。升技 Lv10 的結晶、聖杯、每名從者的硬幣使用獨立欄位。每項提供 `owned / needed / missing / remaining`，未知為 `null`、已知零為 `0`。推演在 Box 副本扣料。等級成本以正常成功、每次最多 20 張全職五星種火計算，採強化當下等級與稀有度的 QP 費率。經驗值缺漏時以當級起點試算並揭露。[強化費用與等級資料](https://fgo.wiki/w/%E6%B8%B8%E6%88%8F%E6%95%B0%E6%8D%AE%E5%9F%BA%E7%A1%80) · [五星種火](https://grandorder.gamepress.gg/c/materials/hellfire-of-wisdom-all) · [Lv100 後的聖杯與硬幣](https://grandorder.gamepress.gg/p/servant-coins-append-skills-reaching-level-120)
- 在公開冬木兩波的回歸中，滿破冬之結晶供給 75% NP，泳裝貞德二技 Lv1 補 20%，搜尋得到確實的 5% 缺口。Advisor 找出最低 Lv4（26%），定價為 1,800,000 QP、17 個弓之輝石（6002）、5 個弓之魔石（6102）、0 個結晶。給定恰好足夠的庫存，扣後 QP 為 0，再播兩波得到零隨機證據。[冬之結晶](https://api.atlasacademy.io/nice/NA/equip/9405500) · [泳裝貞德技能與配方](https://api.atlasacademy.io/nice/NA/servant/203200)
- 另一個回歸案例的主動技 Lv1→2 需要 10,000 QP，50,000 持有量扣後為 40,000，素材缺 2 個；同一缺口的另一解需要 120 枚該從者硬幣。測試涵蓋缺結晶與未知硬幣的排序、升靈基／等級和聖杯前置、庫存已知為零、原 Box 保存及達標後傷害重播。
- 常設 Free Quest 以當服已開的可重複最終 Phase、AP、活動與曜日限制篩選，依每 AP 預期掉量取前三名。當服快取或指定 Phase 的有效掉落樣本可覆寫跨服參考值。離線 Domus 資料取自 Chaldea `02058fc7d743965446b1ceaad6ac240b04e92048` 的 `domusVer 1779642278`，保留 96 種素材、399 個關卡的 2,435 筆正掉落率。結果列出樣本來源服、來源頁、關卡頁、場數（如有）及精確分數。例如素材 6503、關卡 93000301 的 JP 樣本為 2,311 場、107/2000 個／AP。各服開放進度與具備有效樣本的品項會限制推薦。[固定版本掉落資料](https://github.com/chaldea-center/chaldea-data/blob/02058fc7d743965446b1ceaad6ac240b04e92048/dist/dropData.json) · [Domus 資料模型](https://github.com/chaldea-center/chaldea/blob/99989d0c70f07c943289f5f745682fb9982a3189/lib/models/gamedata/drop_rate.dart)

## FGA master 相容性

核對的 upstream master commit 為 `1baf9e41bc32c5645bd4ebf251c3455d66dcfce1`。指令依據 Kotlin 的動作解析、目標字元及分波／回合規則。測試涵蓋 `a..i`、`1..3/7/8/M`、兩個及三個選項、括號複合目標、`j/k/l`、`x31`、`t1..t3`、`4/5/6`、`n0..n2`、`,#,`、逗號、空回合、`0` 及令咒 `o1..o3`。[AutoSkillCommand.kt](https://github.com/Fate-Grand-Automata/FGA/blob/1baf9e41bc32c5645bd4ebf251c3455d66dcfce1/scripts/src/main/java/io/github/fate_grand_automata/scripts/models/AutoSkillCommand.kt) · [ServantTarget.kt](https://github.com/Fate-Grand-Automata/FGA/blob/1baf9e41bc32c5645bd4ebf251c3455d66dcfce1/scripts/src/main/java/io/github/fate_grand_automata/scripts/models/ServantTarget.kt)

輸出的 `.fga` 是單層 JSON。整數欄位 `shuffle_cards_wave` 是 32 位 JSON 整數，浮點、字串與越界值會失敗；`autoskill_party` 是字串 `"-1"`，`raid_delay_seconds` 是字串 `"3"`。每波的 `card_priority` 都有完整 `WB, WA, WQ, B, A, Q, RB, RA, RQ`，波與波用換行。兩組助戰圖片欄位是字串陣列，`support_pref_ce_mlb` 是布林，`battle_config_server` 使用 `Jp/En/Tw/Cn/Kr`。支援圖像名稱來自使用者在 FGA 配置的圖片，補刀或假設練度寫入 `autoskill_notes` 並保留 IPC evidence。[BattleConfigCore.kt](https://github.com/Fate-Grand-Automata/FGA/blob/1baf9e41bc32c5645bd4ebf251c3455d66dcfce1/prefs/src/main/java/io/github/fate_grand_automata/prefs/core/BattleConfigCore.kt) · [SupportPrefsCore.kt](https://github.com/Fate-Grand-Automata/FGA/blob/1baf9e41bc32c5645bd4ebf251c3455d66dcfce1/prefs/src/main/java/io/github/fate_grand_automata/prefs/core/SupportPrefsCore.kt) · [上游 JSON 型別測試](https://github.com/Fate-Grand-Automata/FGA/blob/1baf9e41bc32c5645bd4ebf251c3455d66dcfce1/prefs/src/test/java/io/github/fate_grand_automata/prefs/BattleConfigFileTest.kt)

公開 build 1892 匯出含 `ab2c2dfgi25,#,5,#,5`、助戰 Bella Lisa 和隊伍字串 `"5"`。回歸直接解碼該發文全部 14 個欄位的原始 1,574 位元組 JSON，SHA-256 為 `2ddca474df39e37cb2568e8ad786dd0cd7204d8e605d8b4431ff52fdd1bc06a5`，另核對本工具的三波 golden。Android FGA APK 匯入、圖片比對及實機點擊尚未驗證。讀取第三方設定時僅回傳本工具支援的欄位。[公開原始匯出](https://github.com/Fate-Grand-Automata/FGA/issues/1469#issuecomment-1334760348) · [已驗匯出檔](../fixtures/fga/issue-1469.fga) · [本機完整 golden](../fixtures/fga/three-wave.fga)

## 本機匯入

`import_box` 接收使用者選擇的格式、伺服器、profile、可選 Chaldea 使用者索引及檔案位元組。支援 manual、chaldea、toplogin；檢查已有的服別標記與養成範圍。toplogin 經解碼後只挑選從者、禮裝、技能、靈基、硬幣、素材、QP 和御主禮裝所需欄位，再寫入單筆 Box 修訂。缺少可驗證服別標記的檔案依使用者明確選擇。

一次性伺服器只繫結 `127.0.0.1`。啟動回傳實際連接埠與一次性 URL，傳送方式為 `POST`、`Content-Length` 和 `application/json` 或 `application/octet-stream`，上限 128 MiB。狀態涵蓋 idle、listening、importing、completed、failed、cancelled。列出的本機網卡是介面資訊；可用性另外探測 loopback 綁定。重複啟動、占用連接埠、錯誤上傳、取消、成功關閉／釋放埠都經測試。可選 TLS 模式的 `GET /cert` 提供該次本機服務自行產生的公開憑證，測試用獨立 TLS 用戶端核對內容。

JP、NA、TW、CN、KR 各用一份去識別離線 fixture，分別經檔案位元組與真的本機 HTTP 成功入庫。遊戲登入流量擷取的可用性欄位固定為 `live_game_capture=false`。驗收範圍不包含五服帳號登入、真實遊戲伺服器封包、第三方 TLS 或系統信任安裝。[五服輸入資料](../fixtures/import) · [HTTP／TLS 整合測試](../crates/application/tests/selected_import.rs)

## Tauri IPC

下表是 `apps/desktop/src-tauri/src/main.rs` 註冊的 27 個命令。包含請求物件的命令以 `invoke(name, {request: ...})` 呼叫，其他命令直接傳具名引數。耗時的同步工作移至阻塞工作執行緒。[註冊與命令簽章](../apps/desktop/src-tauri/src/main.rs) · [實際 JSON 呼叫與回傳斷言](../apps/desktop/src-tauri/src/ipc_tests.rs)

| 領域 | 命令 |
| --- | --- |
| 圖鑑與關卡 | `catalog_status`, `refresh_catalog`, `catalog_data`, `quest_phase`, `list_quests`, `material_lookup` |
| Box 與時間 | `player_snapshot`, `import_box`, `save_preset`, `use_preset`, `set_timing_override`, `preview_np` |
| 規劃與養成 | `check_constraints`, `simulate_plan`, `search_plans`, `saved_search`, `compare_bonuses`, `advise_upgrades` |
| FGA | `export_fga`（含 metadata）, `export_fga_file`（平面 JSON）, `export_autoskill`（字串）, `parse_fga`, `parse_autoskill` |
| 一次性匯入器 | `importer_availability`, `importer_start`, `importer_status`, `importer_stop` |

`simulate_plan` 的 `request` 就是 [公開重播計畫](../fixtures/planner/public-plan.json)。`search_plans` 與 `compare_bonuses` 使用同一 `context`，另傳 `search`。可省略 `parties`、`positions` 和 `scripts` 讓系統從 Box 產生候選及腳本。`advise_upgrades` 直接接收搜尋的 `near[i]`。舊圖鑑如缺少養成和戰鬥欄位，`catalog_status.planning_ready` 為 false，執行一次 `refresh_catalog` 即可更新到本機 projection 4。

桌面測試使用和正式啟動相同的命令註冊表、序列化邊界及每次重新開啟的檔案型 SQLite。公開圖鑑連線由 sync 命令驗證；離線 IPC 測試只對 `refresh_catalog` 驗證非法服別拒絕。本輪沒有執行 WebView 視覺操作、安裝程式封裝或 Android 實機驗收。
