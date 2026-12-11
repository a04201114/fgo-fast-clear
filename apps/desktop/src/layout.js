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
export function importState({ busy, error, meta, preview, complete }) {
  if (error) return error;
  if (complete) return "S5";
  if (preview || busy === "verify" || busy === "commit") return "S4";
  if (meta) return "S3";
  return busy ? "S2" : "S0";
}
export const fallbacks = ["chaldea", "toplogin"];
