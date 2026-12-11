export const regions = {
  JP: "日服",
  NA: "美服",
  TW: "台服",
  CN: "簡中服",
  KR: "韓服",
};
export const regionOptions = [
  { code: "JP", name: "日服", reset: "UTC+9 · 00:00 換日" },
  { code: "NA", name: "美服", reset: "UTC+0 · 00:00 換日" },
  { code: "TW", name: "台服", reset: "UTC+8 · 00:00 換日" },
  { code: "CN", name: "簡中服", reset: "UTC+8 · 00:00 換日" },
  { code: "KR", name: "韓服", reset: "UTC+9 · 00:00 換日" },
];
export const weekdays = ["週日", "週一", "週二", "週三", "週四", "週五", "週六"];
export const byteLimit = 128 * 1024 * 1024;
const safeKeys = new Set(
  "response nid resCode cache replaced updated userGame userSvt userSvtStorage userSvtAppendPassiveSkill userSvtAppendPassiveSkillLv userItem userEquip userSvtCoin id svtId lv qp num limitCount adjustAtk treasureDeviceLv1 skillLv1 skillLv2 skillLv3 itemId equipId unlockNums updatedAt".split(
    " ",
  ),
);

export function maskedPrefix(bytes) {
  const prefix = new TextDecoder().decode(bytes.subarray(0, 2048));
  let output = "";
  for (let i = 0; i < prefix.length;) {
    const c = prefix[i++];
    if (c === '"') {
      const start = i;
      let closed = false;
      while (i < prefix.length) {
        const x = prefix[i++];
        if (x === "\\") i += 1;
        else if (x === '"') {
          closed = true;
          break;
        }
      }
      const word = prefix.slice(start, i - 1);
      const key = closed && /^\s*:/.test(prefix.slice(i));
      output += key && safeKeys.has(word) ? JSON.stringify(word) : '"•••"';
    } else if (/[{}\[\],:\s]/.test(c)) {
      output += c;
    } else {
      while (i < prefix.length && !/[{}\[\],:\s"]/.test(prefix[i])) i++;
      output += "•••";
    }
  }
  return output;
}

export function inspectBox(bytes, source) {
  if (!bytes.length || bytes.length > byteLimit)
    throw new Error("請選擇 1 B 到 128 MiB 的檔案");
  let doc;
  try {
    const text = new TextDecoder("utf-8", { fatal: true })
      .decode(bytes)
      .replace(/^\uFEFF/, "");
    doc = JSON.parse(text);
  } catch {
    throw new Error("無法讀取 UTF-8 JSON。請貼上完整 Response 或重新選檔。");
  }
  if (!doc || Array.isArray(doc) || typeof doc !== "object")
    throw new Error("請選擇 JSON 物件");
  if (source === "portable") {
    if (
      doc.box_version !== 1 ||
      typeof doc.region !== "string" ||
      !Object.hasOwn(regions, doc.region) ||
      !Array.isArray(doc.servants) ||
      !Array.isArray(doc.equips)
    )
      throw new Error("請選擇去識別 Box v1");
    return { region: doc.region };
  }
  if (source === "chaldea") {
    if (
      Number(doc.version) !== 4 ||
      !Array.isArray(doc.users) ||
      !doc.users.length
    )
      throw new Error("需要 Chaldea UserData v4 的本地備份");
    const accounts = doc.users.map((user, index) => {
      if (!user || Array.isArray(user) || typeof user !== "object")
        throw new Error("備份內的帳號格式不正確");
      const code = user.region == null ? "JP" : user.region;
      if (
        typeof code !== "string" ||
        !Object.hasOwn(regions, code.toUpperCase())
      )
        throw new Error("檔案內有未支援的服別");
      const region = code.toUpperCase();
      return { index, region, count: Object.keys(user?.servants || {}).length };
    });
    const selected = Number(doc.curUserKey ?? 0);
    return { accounts, index: accounts[selected] ? selected : 0 };
  }
  const sections = [doc.cache?.replaced, doc.cache?.updated].filter(
    (x) => x && typeof x === "object" && !Array.isArray(x),
  );
  if (!sections.length)
    throw new Error(
      "找不到 cache.replaced 或 cache.updated。請確認貼上的是 Response。",
    );
  if (
    Object.hasOwn(doc, "response") &&
    (!Array.isArray(doc.response) ||
      !doc.response.some((r) => r?.nid === "toplogin" && r.resCode === "00"))
  )
    throw new Error("沒有成功的 toplogin 回應");
  if (
    !sections.some((s) =>
      [
        "userSvt",
        "userSvtStorage",
        "userItem",
        "userEquip",
        "userSvtCoin",
        "userGame",
      ].some((k) => Array.isArray(s[k])),
    )
  )
    throw new Error("回應缺少可匯入的養成資料表");
  let region = doc.region;
  if (
    Object.hasOwn(doc, "region") &&
    (typeof region !== "string" || !Object.hasOwn(regions, region))
  )
    throw new Error("回應內有未支援的服別");
  if (sections.some((s) => Object.hasOwn(s, "globalUser"))) {
    if (region && region !== "NA") throw new Error("回應內的服別標記不一致");
    region = "NA";
  }
  return { preview: maskedPrefix(bytes), region };
}

export const presets = [
  { label: "滿配", level: 100, skill: 10 },
  { label: "常用", level: 90, skill: 10 },
  { label: "日常", level: 80, skill: 9 },
  { label: "剛拿到", level: 1, skill: 1 },
  { label: "練度未填", level: null, skill: null },
];
export const coreNumbers = [284, 150, 215, 316, 314, 241, 37, 90];
export const classes = {
  saber: "劍",
  archer: "弓",
  lancer: "槍",
  rider: "騎",
  caster: "術",
  assassin: "殺",
  berserker: "狂",
};
export function unsure(player) {
  return Object.values(player?.servants || {}).filter((s) =>
    [s.card.level, s.np_level, ...s.skills].some(
      (f) => !f || ["missing", "assumed"].includes(f.origin),
    ),
  ).length;
}
export function supportFor(unit, ce, mlb) {
  if (!unit?.np) return [];
  const assumed = (value) => ({ origin: "assumed", value });
  const card = (item, level, asc) => ({
    id: item.id,
    level: assumed(level),
    limit_count: assumed(asc),
    location: { origin: "missing" },
  });
  return [
    {
      unit: {
        source: "support",
        servant: {
          card: card(unit, Math.min(90, unit.maxLevel), 4),
          np_level: assumed(1),
          skills: Array(3).fill(assumed(10)),
          appends: Array(5).fill(assumed(0)),
          fou_atk: assumed(1000),
          grails: assumed(0),
        },
        ce: ce ? card(ce, 1, mlb ? 4 : 0) : null,
      },
      np: unit.np,
      appearance: null,
    },
  ];
}
