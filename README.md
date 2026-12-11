# FGO Fast Clear（FGO 自動最快通關計算器）

[![Android arm64 APK](https://github.com/a04201114/fgo-fast-clear/actions/workflows/android-apk.yml/badge.svg)](https://github.com/a04201114/fgo-fast-clear/actions/workflows/android-apk.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

一款以 **Rust 核心 + Tauri 2（Android APK / 桌面端）** 打造、純本機運算的 *Fate/Grand Order* 周回配隊計算器。只需給定**目標關卡、個人 Box 與加成條件**，即可於搜尋條件與模型假設範圍內反推**體感秒數最短**的周回陣容，並直接匯出給 Fate/Grand Automata（FGA）使用。

---

## 目錄

- [核心特色](#核心特色)
- [下載與安裝（Android APK）](#下載與安裝android-apk)
- [快速上手](#快速上手)
  - [1. 同步圖鑑與匯入 Box（四種方式）](#1-同步圖鑑與匯入-box四種方式)
  - [2. 選擇關卡與設定約束條件](#2-選擇關卡與設定約束條件)
  - [3. 匯出至 FGA](#3-匯出至-fga)
- [專案架構與本機建置](#專案架構與本機建置)
  - [Rust Workspace 模組切分](#rust-workspace-模組切分)
  - [常用測試與開發指令](#常用測試與開發指令)
  - [Tauri 2 Android 建置環境需求](#tauri-2-android-建置環境需求)
- [資料來源署名](#資料來源署名)
- [免責聲明](#免責聲明)
- [授權條款（MIT License）](#授權條款mit-license)

---

## 核心特色

- **給定「關卡＋Box＋加成」自動反推最快陣容**：依據實測或估算寶具動畫秒數、按鍵操作與換人開銷，在搜尋上限、隊伍範圍與時間估值內排序體感耗時最短的周回隊伍，而不只是單純算傷害。
- **0.9x 零隨機驗算＋省鍵裁剪**：預設在模型假設下以最低 `0.9x` 傷害亂數與每段 Hit 過量擊殺（Overkill）驗證傷害與 NP 回收，並自動裁剪冗餘技能按鍵與非必要換人（實際「最快」與「穩過」均受搜尋上限、隊伍範圍、時間估值與模型假設限制）。
- **「差一點點」養成建議**：當現有練度略差一線時，透過實際戰鬥重播評估最小養成成本，並明確標註是否需要消耗 **Lv.10 傳承結晶** 或 **聖杯** 等稀缺資源，幫助決定是否值得投入。
- **直屏／橫屏 6 種響應式版面**：Android 與瀏覽器預覽共用 6 種視窗模式——直屏 `P`／緊湊直屏 `PS`、橫屏單欄 `LC`／橫屏雙欄 `LD`、中等視窗 `M` 與平板寬屏 `T`（扣除邊距與側邊導覽列後內容寬度達 584px 啟用雙欄、結果頁寬 ≥ 1200px 且內容寬 ≥ 956px 顯示三欄固定 FGA 匯出欄、波次時間軸於 632px 以上並排呈現）；螢幕旋轉時就地切換並於同行程內保留進行中的匯入與搜尋狀態（桌面端殼層維持單欄版面）。
- **本機 SQLite 快取與去識別移轉**：支援 JP / NA / TW / CN / KR 五大伺服器公開圖鑑同步；已完成快取的圖鑑、關卡與 Box 查表、試算與配隊皆可於本機離線執行，**但初次同步或載入尚未快取的關卡階段資料仍需網路連線**；並支援以去識別 Box JSON v1 在電腦與手機間安全移轉資料。

---

## 下載與安裝（Android APK）

### 系統需求

- **作業系統**：Android 9（API 28）含以上
- **CPU 架構**：`arm64-v8a`（64 位元 ARM 裝置）

### 取得 APK

目前本倉庫**尚無正式 GitHub Releases（0 筆）**，APK 僅透過 **GitHub Actions Artifacts** 提供下載：

- 每次推送至 `main` 分支都會透過 [.github/workflows/android-apk.yml](.github/workflows/android-apk.yml) 自動編譯 APK。
- **需登入 GitHub 帳號**後前往 [Actions → Android arm64 APK](https://github.com/a04201114/fgo-fast-clear/actions/workflows/android-apk.yml)，點選最新一次成功的工作流，在頁面下方 **Artifacts** 區塊下載 `fgo-fast-clear-arm64-<commit>` 並解壓取得 `fgo-fast-clear-arm64.apk`（Artifact 保留 30 天）。

### 安裝與注意事項

- 首次透過瀏覽器或檔案管理器安裝時，需於 Android 系統設定中允許「安裝未知來源應用程式」。
- **測試簽章來源一致性**：CI 自動建置的 APK 目前採用開發／測試簽章（`FGO_APK_DEV_SIGN=1`）。若裝置上先前安裝的版本來自**不同建置來源或不同簽章金鑰**（例如本機自行編譯版與 GitHub Actions 下載版之間切換），Android 會因簽章不一致拒絕直接覆蓋安裝；請先備份資料或解除安裝舊版後再重新安裝。

---

## 快速上手

首次開啟 App 後，請先選擇遊玩的伺服器（`JP` / `NA` / `TW` / `CN` / `KR`）並執行一次圖鑑同步，即可開始使用以下流程：

### 1. 同步圖鑑與匯入 Box（四種方式）

本工具提供四種純本機 Box 來源（**不包含任何即時遊戲封包擷取、VPN 或代理攔截功能**），所有檔案／貼上匯入皆設 128 MiB 上限與 5 分鐘逾時保護，替換現有 Box 後並提供 10 秒內「復原」操作。**目前桌面 UI 與 Android SAF 的一般匯入路徑會先解析未壓縮的純 UTF-8 JSON 檔／文字，請使用未壓縮 JSON**（底層 Rust `fgo-importer` 解碼器另支援 gzip / zlib / raw DEFLATE 與 Base64 封裝，供 CLI 與函式庫呼叫使用）：

#### 方式 A：匯入 Chaldea `UserData` v4 JSON（推薦）
- 支援 Chaldea 匯出的未壓縮 `UserData` v4 UTF-8 JSON 檔案。
- **Chaldea 行動版匯出路徑**：
  > `設置` → `資料` → `用戶資料` → `用戶資料(本地)` → `另存新檔`
- 將存好的檔案於本 App 匯入即可讀取從者、禮裝、魔術禮裝與素材庫存。若匯入檔案未紀錄從者目前等級，系統會依靈基再臨階段的最低等級門檻做保守估算，並於計算結果中清楚標示所採用的假設值。

#### 方式 B：去識別 Box JSON 跨裝置匯出／Android SAF 匯入
- **電腦版匯出**：於桌面端 Box 頁面完成匯入或手動編輯後，點選 **匯出去識別 Box JSON** 產出 `box_version: 1` 的本機 JSON 檔，移轉至目標裝置。
- **Android 端 SAF 匯入**：點選 **匯入去識別 Box**，透過系統檔案選擇器（Storage Access Framework / `ACTION_OPEN_DOCUMENT`）選取未壓縮的本機 JSON 檔案；App 不保留永久 URI 權限，於檢視偵測到的服別與統計摘要並手動確認後才寫入 SQLite。
- **去識別設計**：僅匯出公開圖鑑 ID 與欄位狀態（服別、從者與經驗、禮裝、素材／QP、從者硬幣、魔術禮裝與五星種火），**不含帳號 ID、暱稱、來源檔名、原始卡片序號或任何登入憑證**；惟養成與庫存組合本身仍具識別性，仍請妥善私密保存。詳細規格與邊界說明見 [docs/landscape-import.md](docs/landscape-import.md)。

#### 方式 C：純本機貼上 `toplogin` 資料
- 支援於 UI 直接貼上自行持有的未壓縮 UTF-8 JSON 格式 `toplogin` 回應文字（上限 128 MiB；若為壓縮或 Base64／URL-encoded 封裝資料，請先解碼為純 JSON，或改由底層 Rust CLI／函式庫匯入）。
- **隱私與安全設計**：所有解析皆於**本機記憶體內完成**，僅擷取從者、禮裝、魔術禮裝等養成狀態寫入本機 SQLite，**解析後不留存任何敏感憑證、Session 或帳號識別資料，亦不會上傳至任何遠端伺服器**。

#### 方式 D：核心拐手動快選＋預設練度階級試算
- 不需要匯出存檔也能立即試算：透過內建清單快速勾選常用核心輔助（如阿爾托莉雅・Caster、奧伯龍、光之高揚斯卡婭等）與主力打手，設定寶具等級並套用 **5 組預設練度階級**（「滿配」Lv.100 技 10、「常用」Lv.90 技 10、「日常」Lv.80 技 9、「剛拿到」Lv.1 技 1、「練度未填」），快速驗證陣容方向；**目前 UI 無自由輸入 ATK 功能**（總 ATK 覆寫僅於後端 API／CLI `preview` 提供）。

### 2. 選擇關卡與設定約束條件

- **關卡選擇**：
  - **活動關卡**：自動依伺服器目前開放時間列出活動與自由關卡。
  - **日常關卡**：依各服當地星期自動判別修煉場／種火開放狀態。
  - **素材反查**：輸入欲刷取的素材，系統依實際掉落期望與 AP 效率排序候選關卡。
  - **快取邊界**：已快取之關卡階段可離線試算；初次選取或尚未快取的關卡資料仍須連線自 Atlas Academy 抓取。
- **配隊約束設定**：
  - **活動 6 加成 / 5 加成**：可指定全隊 6 張活動／羈絆加成禮裝，或放寬為 5 加成（留 1 格給黑杯／NP 禮裝等輸出禮裝）。
  - **後排蹭絆位**：指定保留的後排蹭絆格數，並控制是否允許使用換人禮裝。
  - **Cost 上限**：預設不限；勾選「限制 Cost」後預填 `115` 並可手動調整上限值（非依御主等級自動換算），用以排除超重組合。
  - **0.9x 零隨機驗算 vs 允許補刀**：預設在搜尋上限、隊伍範圍、時間估值與模型假設下，強制以 0.9x 最低亂數驗算每波擊殺；若 Box 練度暫時不足，可切換允許補刀，或檢視「差一點點」養成建議（附 **Lv.10 傳承結晶／聖杯** 稀缺標註）。

### 3. 匯出至 FGA

找到滿意的陣容後，提供以下方式無縫銜接 [Fate/Grand Automata (FGA)](https://github.com/Fate-Grand-Automata/FGA)：

- **匯出／分享單檔 `.fga`**：產出同時相容 **FGA 官方正式版與 Preview 版** 的 `.fga` 檔案。可透過系統檔案對話框儲存（Android 亦支援透過系統分享選單直接傳送 `.fga`），再於 FGA 進入 Battle Configs → **Import** 匯入整組隊伍與技能指令。
- **一鍵複製 `autoskill_cmd`**：若已在 FGA 建好腳本，可直接一鍵複製 `autoskill_cmd` 指令字串貼入使用。

---

## 專案架構與本機建置

### Rust Workspace 模組切分

根目錄 `Cargo.toml` 包含 13 個 Workspace 成員（12 個核心函式庫 crate 與 1 個 Tauri 2 應用程式殼層）：

| Crate / 目錄 | 職責說明 |
| --- | --- |
| `fgo-domain` (`crates/domain`) | 核心領域模型（`GameData`、`PlayerSnapshot`、`QuestSnapshot`、`SolveRequest`、`BattlePlan`）與寶具動畫秒數表 |
| `fgo-storage` (`crates/storage`) | 內建 SQLite（`rusqlite` bundled）資料庫、Schema Migration（`001`–`006`）、Box 版本歷史與動畫秒數覆寫快取 |
| `fgo-catalog` (`crates/catalog`) | Atlas Academy 多伺服器（JP / NA / TW / CN / KR）公開資料同步客戶端與範例 |
| `fgo-quest` (`crates/quest`) | 活動與日常關卡開放判定、素材掉落期望與 AP 效率計算 |
| `fgo-importer` (`crates/importer`) | 純本機 `toplogin`、Chaldea `UserData` v4、去識別 Box JSON v1 與手動預設匯入／匯出解析器 |
| `fgo-simulator` (`crates/simulator`) | 多波次戰鬥狀態機、0.9x 最低亂數傷害公式與每段 Hit 過量擊殺／NP 回收模擬 |
| `fgo-constraints` (`crates/constraints`) | 隊伍合法性、Cost、加成禮裝、後排蹭絆位與換人規則驗證 |
| `fgo-solver` (`crates/solver`) | 基於 Rayon 的平行陣容搜尋、體感秒數排序與省鍵裁剪 |
| `fgo-advisor` (`crates/advisor`) | 以實際重播驗證的「差一點點」養成建議，含 Lv.10 傳承結晶／聖杯稀缺資源標註 |
| `fgo-fga-export` (`crates/fga-export`) | 單檔 `.fga` 與 `autoskill_cmd` 匯出（相容 FGA 官方版與 Preview 版） |
| `fgo-application` (`crates/application`) | 整合應用層 API、`preview`／`replay` CLI 範例與端對端整合測試 |
| `fgo-local-bridge` (`crates/local-bridge`) | 桌面端本機回環（loopback）一次性匯入橋接（Android 目標已排除） |
| `fgo-desktop` (`apps/desktop`) | Tauri 2 殼層（`src-tauri/`）與 React 19 + Vite 6 前端介面（`src/`） |

### 常用測試與開發指令

> **提醒**：若要在完全離線環境加上 `--offline`，請先於有網路時執行一次 `cargo fetch --locked` 預熱 Cargo 快取。目前主線測試基準為 **Rust 83 項、Node 5 項、Vitest 23 項**全部通過。

```bash
# 執行全部 Rust Workspace 單元與整合測試（83 tests）
cargo test --workspace --locked

# 檢查 Rust 型別編譯與程式碼格式
cargo check --workspace --locked
cargo fmt --check

# 前端相依安裝、測試與正式建置
# npm test 會依序執行 node --test src/box-data.test.js（5 tests）
# 與 vitest run src/layout.test.js src/import.test.jsx（23 tests）
cd apps/desktop
npm ci
npm test
npm run build
```

如需於桌面端啟動開發模式（需預先安裝 [Tauri 2 系統相依套件](https://v2.tauri.app/start/prerequisites/)）：

```bash
cd apps/desktop
npm run tauri -- dev
```

亦可直接透過 CLI 執行單次圖鑑同步與傷害預覽（後端驗證紀錄見 [docs/backend-m3-m5.md](docs/backend-m3-m5.md)，橫屏與去識別 Box 移轉細節見 [docs/landscape-import.md](docs/landscape-import.md)）：

```bash
cargo run -p fgo-catalog --example sync -- public.sqlite3 NA 93000001 3
cargo run -p fgo-application --example preview -- public.sqlite3 NA demo fixtures/import/public-demo-box.json 1 701602 93000001 3 2
```

### Tauri 2 Android 建置環境需求

本專案的 Android CI 建置流程定義於 [.github/workflows/android-apk.yml](.github/workflows/android-apk.yml)，本機建置需準備以下環境：

- **JDK 17**（建議 Eclipse Temurin 17）
- **Node.js 22+**（CI 固定 `22.18.0`）與 npm
- **Rust 工具鏈**（CI 固定 `1.100.1`）並安裝 Android ARM64 目標：
  ```bash
  rustup target add aarch64-linux-android
  ```
- **Android SDK 與 NDK**：
  - Android Command-line Tools 與 `platform-tools`
  - `platforms;android-37.0`、`build-tools;37.0.0`
  - `ndk;28.2.13676358`
  - 設定環境變數 `ANDROID_HOME` 與 `NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358`
- **Linux 主機額外相依套件**（Ubuntu / Debian）：
  ```bash
  sudo apt-get install -y --no-install-recommends \
    libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
    libayatana-appindicator3-dev libxdo-dev patchelf
  ```

建置 `arm64-v8a` APK（於 `apps/desktop` 目錄下執行）：

```bash
FGO_APK_DEV_SIGN=1 npm run tauri -- android build --ci --apk --target aarch64 --split-per-abi
```

建置完成後的 APK 位於：
`apps/desktop/src-tauri/gen/android/app/build/outputs/apk/arm64/release/app-arm64-release.apk`

可透過根目錄腳本驗證 APK v2 簽章、`arm64-v8a` ABI、16 KiB ZIP／ELF 頁對齊、Manifest 權限邊界、不含私密檔案，以及 APK 內嵌 `assets/fgo-fast-clear/LICENSE` 與本倉庫 MIT 授權檔一致：

```bash
python3 scripts/verify_android.py \
  apps/desktop/src-tauri/gen/android/app/build/outputs/apk/arm64/release/app-arm64-release.apk \
  --merged apps/desktop/src-tauri/gen/android/app/build/intermediates/merged_manifests/arm64Release/processArm64ReleaseManifest/AndroidManifest.xml
```

---

## 資料來源署名

本專案得以運作有賴以下社群公開資料與開源專案：

- **[Atlas Academy](https://atlasacademy.io/)**：提供五大伺服器（JP / NA / TW / CN / KR）公開遊戲資料匯出與 API（從者、禮裝、魔術禮裝、關卡、敵人配置、素材掉落與戰鬥公式文件；[API Docs](https://api.atlasacademy.io/docs)）。
- **[AppMedia](https://appmedia.jp/fategrandorder/75154356)**：部分熱門周回從者之 2 倍速寶具演出秒數基準參考自 AppMedia 公開實測整理（同裝置環境於 Fuyuki X-B 多次實測之中位數）；未收錄之寶具或靈衣則以目標類型與 Hit 數進行標記估算，並支援使用者於本機自訂秒數覆寫。
- **[Chaldea](https://github.com/chaldea-center/chaldea)**：`UserData` v4 與 `toplogin` 欄位結構解析參考自 Chaldea 開源專案之資料模型定義。
- **[Fate/Grand Automata (FGA)](https://github.com/Fate-Grand-Automata/FGA)**：`.fga` 檔案匯出結構與 `autoskill_cmd` 語法相容參考自 FGA 開源專案。

---

## 免責聲明

- 本專案為玩家社群製作之**非官方開源輔助計算工具**，與 TYPE-MOON、FGO PROJECT、Lasengle Inc.、Aniplex Inc. 以及各地區代理商無任何關聯、贊助或官方授權關係。
- *Fate/Grand Order* 及其所有角色、圖示、名稱、遊戲數據與相關商標之著作權均歸其各自權利人所有。
- 本工具僅進行純本機數據試算、配隊規劃與設定檔格式匯出，**不會修改遊戲檔案、不會即時抓取、攔截或干預遊戲封包，也不會收集或上傳任何玩家帳號資訊**。使用任何第三方輔助工具（含 FGA）前請自行評估並遵守遊戲服務條款，開發者不對因使用本工具所衍生之任何風險負責。

---

## 授權條款（MIT License）

本專案採用 **[MIT License](LICENSE)** 開源授權，Android APK 亦於 `assets/fgo-fast-clear/LICENSE` 內嵌相同授權全文。

```text
MIT License

Copyright (c) 2026 a04201114

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
