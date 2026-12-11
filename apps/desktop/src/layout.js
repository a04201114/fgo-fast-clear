export function layout(
  width,
  height,
  left = 0,
  right = 0,
  page = "box",
  full = false,
) {
  const compact = height < 480;
  const rail = compact ? (width < 400 ? 0 : 72) : width < 600 ? 0 : 80;
  const available = width - left - right;
  const content = available - rail;
  const mode = compact
    ? !rail
      ? "PS"
      : content < 584
        ? "LC"
        : "LD"
    : width < 600
      ? "P"
      : width < 840
        ? "M"
        : "T";
  const dual = !!rail && content >= 584;
  const third =
    dual &&
    height >= 480 &&
    page === "results" &&
    width >= 1200 &&
    content >= 956 &&
    !full;
  const space = available - (full ? 0 : rail) - (third ? 372 : 0) - 24;
  const desired =
    mode === "T"
      ? page === "quest"
        ? 400
        : 360
      : page === "results"
        ? 320
        : Math.round(space * 0.4);
  const first = dual ? Math.min(space - 320, Math.max(240, desired)) : 0;
  return {
    mode,
    rail: full ? 0 : rail,
    compact,
    dual,
    third,
    first,
    second: space - first,
  };
}
export const parallelWaves = (width) => width >= 632;
const pages = ["box", "quest", "results"];
export function checkpoint({ page, dirty, route, index }) {
  return {
    page: pages.includes(page) ? page : "box",
    dirty: dirty === true,
    route: [
      "manual",
      "picker",
      "portable",
      "chaldea",
      "toplogin",
      "detail",
    ].includes(route)
      ? route
      : null,
    index: Number.isInteger(index) && index >= 0 && index < 8 ? index : null,
  };
}
export const importErrors = {
  E3: "無法讀取檔案或剪貼簿。請確認存取權限，重新選取本機檔案。",
  E4: "匯入已超過 5 分鐘。請重新選取資料。",
  E5: "格式、圖鑑或服別驗證失敗。請確認來源與服別，並同步圖鑑後重試。",
};
export function importReason(code, region, regionName = region) {
  const key = String(code || "").trim();
  const label = regionName && regionName !== region ? `${region}（${regionName}）` : region || "目標服別";
  const table = {
    E_CATALOG_SYNC: `無法同步 ${label}的 Atlas 圖鑑。請確認網路連線正常後重試，或先於「設定與紀錄」手動同步圖鑑。`,
    E_CATALOG_MISSING: `尚未下載 ${label}的本機圖鑑。請先同步該服 Atlas 圖鑑後再重新匯入。`,
    E_REGION_MISMATCH: `檔案所屬伺服器與目標服別 ${label}不一致。請確認所選帳號，或先切換至對應伺服器。`,
    E_FORMAT: "檔案格式與目前選擇的匯入方式不符。請確認檔案來源是否正確。",
    E_WRONG_FORMAT_CHALDEA: "偵測到此檔案為 Chaldea UserData v4 備份，請改點下方「改用 Chaldea 匯入」。",
    E_WRONG_FORMAT_PORTABLE: "偵測到此檔案為去識別 Box v1，請改用「匯入去識別 Box」。",
    E_SERVANT_TRAINING: "檔案內有從者練度欄位超出有效範圍（例如等級、靈基、技能或芙芙數值），請更新圖鑑並確認備份內容。",
    E_CE_TRAINING: "檔案內有禮裝等級或突破次數超出有效範圍，請更新圖鑑後重試。",
    E_MYSTIC_CODE: "檔案內有御主禮裝等級超出有效範圍（1–10），請檢查備份後重試。",
    E_EMPTY_BOX: "所選帳號沒有可匯入的從者、禮裝或素材紀錄，請確認是否選錯帳號。",
    E_PARSE: "無法解析 JSON 內容，請確認檔案完整且未損毀後重新選檔。",
  };
  return Object.hasOwn(table, key) ? table[key] : "";
}
export function importState({ busy, error, meta, preview, complete }) {
  if (error) return error;
  if (complete) return "S5";
  if (preview || busy === "verify" || busy === "commit") return "S4";
  if (meta) return "S3";
  return busy ? "S2" : "S0";
}
export const fallbacks = ["chaldea", "toplogin"];
