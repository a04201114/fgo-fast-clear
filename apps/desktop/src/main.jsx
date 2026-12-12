import { checkpoint } from "./layout.js";
import {
  orientation,
  readView,
  saveView,
  useWindow,
  rememberScroll,
  restoreScroll,
  responsive,
} from "./useWindow.js";
import React, {
  useLayoutEffect,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { createRoot } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { Phone, DialogSheet, ErrorCard } from "./ui.jsx";
import { BoxHome, ImportPage, Manual } from "./Box.jsx";
import { QuestPage, QuestDetail, RulePicker, Picker } from "./Quests.jsx";
import { Results, Detail, NearDetail } from "./Results.jsx";
import {
  coreNumbers,
  regionOptions,
  regions,
  supportFor,
  unsure,
} from "./box-data.js";
import { backListener, call, tap } from "./platform.js";
import "./style.css";
import "./landscape.css";

const profile = "phone";
const defaults = {
  event_slots: 0,
  mode: "Guaranteed",
  rear: {},
  command_spells: 0,
};
const blankPrefs = { active: null, region_confirmed: false, regions: {} };
const REGION_STORAGE_KEY = "fgo-region-pref-v1";
function readLocalRegion() {
  try {
    const raw = JSON.parse(localStorage.getItem(REGION_STORAGE_KEY) || "null");
    if (raw?.region_confirmed && Object.hasOwn(regions, raw.active)) {
      return raw.active;
    }
  } catch {}
  return null;
}
function saveLocalRegion(active) {
  try {
    localStorage.setItem(
      REGION_STORAGE_KEY,
      JSON.stringify({ active, region_confirmed: true }),
    );
  } catch {}
}
export function RegionGate({ initial = null, onConfirm }) {
  const [picked, setPicked] = useState(
    initial && Object.hasOwn(regions, initial) ? initial : null,
  );
  const [saving, setSaving] = useState(false);
  async function confirm() {
    if (!picked || saving) return;
    setSaving(true);
    try {
      await onConfirm(picked);
    } finally {
      setSaving(false);
    }
  }
  return (
    <section
      className="regionGate"
      role="dialog"
      aria-modal="true"
      aria-labelledby="regionGateTitle"
    >
      <div className="regionGateBody">
        <header className="regionGateHeader">
          <h1 id="regionGateTitle">選擇遊玩的伺服器</h1>
          <p>
            請先選擇主要遊玩的 FGO
            伺服器。進入後只會顯示該服的活動與今日日常關卡，之後仍可隨時於左上角切換。
          </p>
        </header>
        <div className="regionGrid" role="group" aria-label="FGO 伺服器清單">
          {regionOptions.map(({ code, name, reset }) => (
            <button
              key={code}
              type="button"
              className="regionOption"
              data-region={code}
              aria-pressed={picked === code}
              onClick={() => setPicked(code)}
            >
              <strong>
                {code} · {name}
              </strong>
              <small>{reset}</small>
            </button>
          ))}
        </div>
      </div>
      <div className="regionGateFooter">
        <button
          type="button"
          className="primary"
          disabled={!picked || saving}
          onClick={confirm}
        >
          {saving
            ? "儲存中…"
            : picked
              ? `確認進入（${picked} · ${regions[picked]}）`
              : "請先選擇伺服器"}
        </button>
      </div>
    </section>
  );
}
const baseTabs = [
  ["box", "▦", "Box"],
  ["quest", "⚑", "關卡"],
  ["results", "◷", "結果"],
];
const titles = {
  box: "Box 匯入",
  quest: "關卡與條件",
  results: "結果與匯出",
  portable: "去識別 Box",
  chaldea: "匯入備份",
  toplogin: "貼上 Response",
  manual: "手動快選",
  picker: "選關器",
  rule: "指定條件",
  detail: "陣容詳情",
  near: "養成清單",
};
function searchMessage(e) {
  const t = String(e);
  if (t.includes("cancelled")) return "已取消試算";
  if (t.includes("timed out")) return "試算逾時，請縮小候選或放寬條件。";
  if (t.includes("already running")) return "上一個試算仍在結束中。";
  return "試算無法完成。" + t;
}
export function App() {
  const [prefs, settings] = useState(blankPrefs),
    prefsRef = useRef(blankPrefs),
    saveQueue = useRef(Promise.resolve());
  const [region, setRegion] = useState("JP"),
    regionRef = useRef("JP"),
    [regionConfirmed, setRegionConfirmed] = useState(false),
    regionConfirmedRef = useRef(false),
    [ready, init] = useState(false);
  const [initial] = useState(readView);
  const restored = checkpoint(initial || {});
  const [page, pageTo] = useState(restored.page),
    [route, sub] = useState(
      restored.route && restored.route !== "detail"
        ? { name: restored.route }
        : null,
    ),
    [expanded, expand] = useState(false),
    [summary, setSummary] = useState(null),
    [sheetState, open] = useState(null),
    [snack, setSnack] = useState(null),
    [msg, setMsg] = useState("");
  const [catalog, setCatalog] = useState(null),
    [player, setPlayer] = useState(null),
    [choices, setChoices] = useState(null),
    [loading, work] = useState(false);
  const [selected, setSelected] = useState(null),
    [phaseData, setPhase] = useState(null),
    [result, setResult] = useState(null),
    [dirty, setDirty] = useState(restored.dirty);
  const [job, start] = useState(null),
    [searchError, setSearchError] = useState(""),
    [compare, setCompare] = useState(null),
    [noScarce, setNoScarce] = useState(false),
    [mystic, setMystic] = useState(null);
  const [hideNav, hide] = useState(false);
  const guard = useRef(null),
    prevTab = useRef(null),
    clock = useRef(null),
    seq = useRef(0),
    phaseSeq = useRef(0),
    jobSeq = useRef(0),
    currentJob = useRef(null),
    currentCtx = useRef(0),
    backRef = useRef(null),
    content = useRef(null),
    right = useRef(null),
    replayed = useRef(false),
    firstVisit = useRef(!initial);
  const full = expanded || ["manual", "toplogin"].includes(route?.name);
  const screen = useWindow(page, full);
  const dual = screen.dual && !full;
  const name = route?.name || page;
  const activePlan =
    route?.p || (!route && dual && page === "results" && result?.data.plans[0]);
  const rightName =
    route?.name ||
    (page === "quest"
      ? selected
        ? "questInfo"
        : "picker"
      : activePlan
        ? "detail"
        : "summary");
  const planIndex = result?.data.plans.indexOf(activePlan);
  useEffect(() => {
    if (ready && regionConfirmed)
      saveView(
        checkpoint({ page, dirty, route: route?.name, index: planIndex }),
      );
  }, [page, route, dirty, ready, regionConfirmed, planIndex]);
  useLayoutEffect(() => {
    if (expanded && screen.mode === "P") expand(false);
    for (const el of [content.current, right.current]) restoreScroll(el);
  }, [
    screen.mode,
    screen.first,
    screen.width,
    expanded,
    ready,
    choices,
    result,
    page,
    rightName,
    planIndex,
  ]);
  useEffect(() => {
    if (!ready || !regionConfirmed || !responsive || !isTauri()) return;
    let live = true,
      timer;
    async function reconnect() {
      try {
        const id = await call("current_search");
        if (!live || (currentJob.current && !currentJob.current.reconnected))
          return;
        if (id != null) {
          currentJob.current = { id, reconnected: true };
          start(currentJob.current);
          timer = setTimeout(reconnect, 500);
        } else if (currentJob.current?.reconnected) {
          currentJob.current = null;
          start(null);
          await load(regionRef.current, false, true);
        }
      } catch {
        if (live && currentJob.current?.reconnected) {
          currentJob.current = null;
          start(null);
          setSearchError("試算狀態無法取得");
        }
      }
    }
    reconnect();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [ready, regionConfirmed]);
  const prefRegion = prefs.regions[region] || {},
    rules = { ...defaults, ...prefRegion.rules };
  const toast = useCallback((text, action = null, duration = 3200) => {
    clearTimeout(clock.current);
    setSnack({ text, action });
    clock.current = setTimeout(() => setSnack(null), duration);
  }, []);
  function persist(next) {
    prefsRef.current = next;
    settings(next);
    if (isTauri()) {
      const p = saveQueue.current
        .catch(() => {})
        .then(() => call("set_preferences", { settings: next }))
        .catch(() => toast("偏好設定未能寫入"));
      saveQueue.current = p;
      return p;
    }
    return Promise.resolve();
  }
  function pref(patch, r = regionRef.current) {
    const old = prefsRef.current;
    persist({
      ...old,
      regions: { ...old.regions, [r]: { ...(old.regions[r] || {}), ...patch } },
    });
  }
  function scrollTop() {
    hide(false);

    content.current?.scrollTo?.({ top: 0 });
    right.current?.scrollTo?.({ top: 0 });
  }
  function tab(v) {
    expand(false);
    if (v !== page) {
      prevTab.current = page;
      pageTo(v);
    }
    guard.current = null;
    sub(null);
    open(null);
    scrollTop();
  }
  function root() {
    expand(false);
    guard.current = null;
    sub(null);
    open(null);
    scrollTop();
  }
  function go(name, data = {}) {
    if (guard.current?.()) return;
    guard.current = null;
    hide(false);
    sub({ name, ...data });
    open(null);
    right.current?.scrollTo?.({ top: 0 });
  }
  function sheet(title, body) {
    open({ title, body });
  }
  function cancel() {
    const j = currentJob.current;
    if (j) call("cancel_search", { jobId: j.id }).catch(() => {});
  }
  function invalidate() {
    currentCtx.current++;
    cancel();
    setResult(null);
    setCompare(null);
    setSearchError("");
    setDirty(false);
  }
  function switchRegion(r) {
    if (r !== regionRef.current) {
      invalidate();
      seq.current++;
      phaseSeq.current++;
      setSummary(null);
      setPlayer(null);
      setChoices(null);
      setCatalog(null);
      setSelected(null);
      setPhase(null);
      setMystic(null);
      regionRef.current = r;
      setRegion(r);
      saveLocalRegion(r);
      persist({ ...prefsRef.current, active: r, region_confirmed: true });
    }
    root();
  }
  async function confirmInitialRegion(chosen) {
    if (!Object.hasOwn(regions, chosen)) return;
    regionRef.current = chosen;
    setRegion(chosen);
    saveLocalRegion(chosen);
    await persist({
      ...prefsRef.current,
      active: chosen,
      region_confirmed: true,
    });
    regionConfirmedRef.current = true;
    setRegionConfirmed(true);
  }
  function patchRules(patch) {
    pref({ rules: { ...rules, ...patch } });
    setDirty(true);
  }
  async function ensureCatalog(r) {
    const c = await call("catalog_status", { region: r });
    if (!c.version || !c.planning_ready)
      await call("refresh_catalog", { region: r });
  }
  async function load(r, refresh = false, restore = false) {
    const n = ++seq.current;
    work(true);
    setMsg("");
    try {
      const [c, p] = await Promise.all([
        call(refresh ? "refresh_catalog" : "catalog_status", { region: r }),
        call("player_snapshot", { region: r, profile }),
      ]);
      if (n !== seq.current) return;
      setCatalog(c);
      setPlayer(p);
      if (c.version) {
        const data = await call("picker_catalog", { region: r });
        if (n !== seq.current) return;
        setChoices(data);
      }
      const local = prefsRef.current.regions[r] || {};
      if (restore && c.version && local.quest && local.phase) {
        setSelected({
          id: local.quest,
          phase: local.phase,
          name: "#" + local.quest,
        });
        const saved = await call("saved_search", {
          region: r,
          profile,
          quest: local.quest,
          phase: local.phase,
        });
        if (n !== seq.current) return;
        if (
          saved &&
          saved.catalog.hash === c.version.hash &&
          saved.catalog.timestamp === c.version.timestamp
        ) {
          setResult({ data: saved.result, request: saved.request });
          setDirty(
            JSON.stringify(local.rules || {}) !==
              JSON.stringify(saved.request.context.rules || {}),
          );
          if (firstVisit.current) pageTo("results");
          if (
            restored.route === "detail" &&
            saved.result.plans[restored.index] &&
            !replayed.current
          ) {
            replayed.current = true;
            sub({
              name: "detail",
              p: saved.result.plans[restored.index],
              ctx: saved.request.context,
            });
          }
        }
        const phase = await call("quest_phase", {
          region: r,
          quest: local.quest,
          phase: local.phase,
        });
        if (n === seq.current) {
          setSelected({
            id: local.quest,
            phase: local.phase,
            name: phase.quest.name,
          });
          setPhase(phase);
        }
      }
    } catch {
      if (n === seq.current)
        setMsg(
          isTauri()
            ? "讀取圖鑑或關卡失敗。請檢查連線並重試。"
            : "目前是瀏覽器預覽。請在應用程式中同步圖鑑與操作本機 Box。",
        );
    } finally {
      if (n === seq.current) {
        work(false);
        firstVisit.current = false;
      }
    }
  }
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        if (isTauri()) {
          const [x, pending] = await Promise.all([
            call("get_preferences"),
            call("box_status"),
          ]);
          if (alive && pending) {
            replayed.current = true;
            if (pending.format === "manual" && !pending.preview)
              await call("discard_box", { id: pending.id });
            else {
              pageTo("box");
              sub({
                name: pending.format === "manual" ? "portable" : pending.format,
                recovery: pending,
              });
              firstVisit.current = false;
            }
          }
          if (!alive) return;
          const confirmed = Boolean(
            (x?.region_confirmed || x?.active) &&
              Object.hasOwn(regions, x?.active),
          );
          const r = confirmed ? x.active : "JP";
          const normalized = {
            ...blankPrefs,
            ...(x || {}),
            active: confirmed ? r : null,
            region_confirmed: confirmed,
            regions: x?.regions || {},
          };
          prefsRef.current = normalized;
          settings(normalized);
          regionRef.current = r;
          setRegion(r);
          regionConfirmedRef.current = confirmed;
          setRegionConfirmed(confirmed);
        } else {
          const saved = readLocalRegion();
          if (saved) {
            const next = { active: saved, region_confirmed: true, regions: {} };
            prefsRef.current = next;
            settings(next);
            regionRef.current = saved;
            setRegion(saved);
            regionConfirmedRef.current = true;
            setRegionConfirmed(true);
          }
        }
      } catch {
        if (alive) setMsg("無法載入偏好設定");
      }
      if (alive) init(true);
    })();
    return () => {
      alive = false;
    };
  }, []);
  useEffect(() => {
    if (ready && regionConfirmed) load(region, false, true);
  }, [ready, regionConfirmed, region]);
  async function refresh() {
    if (loading) return;
    invalidate();
    await load(region, true, false);
  }
  async function choose(q, ph) {
    const r = regionRef.current,
      n = ++phaseSeq.current;
    invalidate();
    tab("quest");
    setSelected({ id: q.id, name: q.name || "#" + q.id, phase: ph });
    setPhase(null);
    setMsg("");
    pref({ quest: q.id, phase: ph });
    try {
      const p = await call("quest_phase", {
        region: r,
        quest: q.id,
        phase: ph,
      });
      if (n !== phaseSeq.current) return;
      setSelected({ id: q.id, name: p.quest.name, phase: ph });
      setPhase(p);
      setChoices((old) =>
        old
          ? {
              ...old,
              phases: [
                ...old.phases.filter(([id, k]) => id !== q.id || k !== ph),
                [q.id, ph],
              ],
            }
          : old,
      );
    } catch {
      if (n === phaseSeq.current)
        setMsg("無法載入此服的關卡 Phase。請檢查關卡 ID、Phase 與網路後重選。");
    }
  }
  function committed(r, draft, revision) {
    invalidate();
    const switched = r !== regionRef.current;
    switchRegion(r);
    setSummary({ ...draft, revision });
    const oldRules = prefsRef.current.regions[r]?.rules;
    pref(
      {
        imported: Date.now(),
        ...(oldRules && draft.previous !== revision
          ? { rules: { ...oldRules, rear: {} } }
          : {}),
      },
      r,
    );
    tab("box");
    if (!switched) load(r, false, false);
    tap();
    toast(
      "已匯入 " + draft.servants + " 位從者、" + draft.equips + " 張禮裝",
      draft.previous && draft.previous !== revision
        ? async () => {
            try {
              await call("restore_box", {
                region: r,
                previous: draft.previous,
                current: revision,
              });
              invalidate();
              if (regionRef.current === r) await load(r, false, false);
              setSummary(null);
              toast("已復原上一份 Box");
            } catch {
              toast("Box 已再次更新，無法復原");
            }
          }
        : null,
      10000,
    );
  }
  function makeRequest() {
    const units = choices?.servants || [],
      support = rules.support_servant
        ? units.find((s) => s.id === rules.support_servant)
        : coreNumbers
            .map((n) => units.find((s) => s.collectionNo === n && s.np))
            .find(Boolean) || units.find((s) => s.np);
    const ce = choices?.equips?.find((e) => e.id === rules.support_ce);
    const supports = supportFor(support, ce, rules.support_mlb);
    return {
      context: {
        region,
        profile,
        quest: selected.id,
        phase: selected.phase,
        rules,
      },
      search: {
        supports,
        mystic_code: mystic,
        top: 8,
        max_turns: Math.max(3, Math.min(8, phaseData?.stages.length || 3)),
        max_parties: 64,
        skeleton_nodes: 12000,
        nodes_per_party: 1200,
        prep_per_turn: 3,
      },
    };
  }
  async function compute(op, request) {
    if (currentJob.current) throw new Error("search already running");
    const j = { id: ++jobSeq.current, op },
      version = currentCtx.current;
    currentJob.current = j;
    start(j);
    try {
      const data = await call(op, { request, jobId: j.id, timeoutMs: 45000 });
      if (version !== currentCtx.current) throw new Error("search cancelled");
      return data;
    } finally {
      if (currentJob.current === j) {
        currentJob.current = null;
        start(null);
      }
    }
  }
  async function solve(allowEmpty = false) {
    if (currentJob.current || !selected) return;
    if (
      !phaseData?.stages?.length ||
      phaseData.stages.some((w) => !w.enemies.length)
    ) {
      setMsg(
        phaseData?.region === "JP"
          ? "目前沒有完整敵方資料。請重選有敵方編成的 Phase。"
          : "目前沒有完整敵方資料（含跨服援引 JP 後仍無敵人配置）。請重選有敵方編成的 Phase。",
      );
      return;
    }
    if (!player && allowEmpty !== true) {
      sheet(
        "使用假設助戰試算？",
        <>
          <p>目前沒有 Box。可建立空的手動 Box，使用標示假設練度的助戰試算。</p>
          <button
            className="primary"
            onClick={() => {
              open(null);
              solve(true);
            }}
          >
            以假設助戰試算
          </button>
          <button onClick={() => tab("box")}>前往匯入 Box</button>
        </>,
      );
      return;
    }
    const request = makeRequest(),
      v = currentCtx.current;
    try {
      if (!player) {
        await call("save_preset", {
          region,
          name: "phone-empty",
          input: { servants: [], equips: [] },
        });
        await call("use_preset", { region, name: "phone-empty", profile });
        setPlayer(await call("player_snapshot", { region, profile }));
      }
      if (v !== currentCtx.current) return;
      tab("results");
      setSearchError("");
      setResult(null);
      setCompare(null);
      const data = await compute("search_plans", request);
      if (v !== currentCtx.current) return;
      setResult({ request, data });
      setDirty(
        JSON.stringify({
          ...defaults,
          ...prefsRef.current.regions[region]?.rules,
        }) !== JSON.stringify(request.context.rules),
      );
      tap();
    } catch (e) {
      if (v === currentCtx.current) setSearchError(searchMessage(e));
    }
  }
  async function runCompare() {
    if (compare) return compare;
    if (!result) throw new Error("尚無試算");
    const c = await compute("compare_bonuses", result.request);
    setCompare(c);
    return c;
  }
  function back() {
    if (!regionConfirmedRef.current) return false;
    if (sheetState) {
      open(null);
      return true;
    }
    if (expanded) {
      expand(false);
      return true;
    }
    if (route) {
      if (guard.current?.()) return true;
      guard.current = null;
      sub(null);
      hide(false);
      return true;
    }
    if (prevTab.current && prevTab.current !== page) {
      const prev = prevTab.current;
      prevTab.current = null;
      pageTo(prev);
      scrollTop();
      return true;
    }
    return false;
  }
  backRef.current = back;
  useEffect(() => {
    let alive = true,
      off = () => {};
    backListener(() => backRef.current())
      .then((fn) => {
        if (alive) off = fn;
        else fn();
      })
      .catch(() => {});
    const escape = (e) => {
      if (e.key === "Escape" && backRef.current()) e.preventDefault();
    };
    window.addEventListener("keydown", escape);
    return () => {
      alive = false;
      off();
      window.removeEventListener("keydown", escape);
    };
  }, []);
  function regionSheet() {
    sheet(
      "切換服別",
      <div>
        {Object.entries(regions).map(([k, v]) => (
          <button
            key={k}
            className="serverRow"
            aria-pressed={k === region}
            onClick={() => {
              if (k !== region && dirty) {
                sheet(
                  "切換到 " + k + "？",
                  <>
                    <p>{region} 的條件會保留。</p>
                    <button className="primary" onClick={() => switchRegion(k)}>
                      切換到 {v}
                    </button>
                  </>,
                );
              } else switchRegion(k);
            }}
          >
            <strong>
              {k} · {v}
            </strong>
            <small>
              {k === region
                ? "目前服別"
                : prefs.regions[k]?.imported
                  ? "已匯入 Box"
                  : "其他服別"}
            </small>
          </button>
        ))}
      </div>,
    );
  }
  function menu() {
    sheet(
      "設定與紀錄",
      <>
        {responsive && (
          <label>
            畫面方向
            <select
              defaultValue={localStorage.getItem("orientation") || "system"}
              onChange={(e) => {
                const mode = e.target.value;
                orientation(mode)
                  .then(() => localStorage.setItem("orientation", mode))
                  .catch(() => toast("無法套用畫面方向"));
              }}
            >
              <option value="system">跟隨系統</option>
              <option value="portrait">鎖定直向</option>
              <option value="landscape">鎖定橫向</option>
            </select>
          </label>
        )}
        <h3>資料更新</h3>
        <p>
          {region} · {catalog?.version?.hash || "尚無本機圖鑑"}
        </p>
        <button
          onClick={() => {
            open(null);
            refresh();
          }}
        >
          同步 Atlas 圖鑑
        </button>
        <h3>匯出紀錄</h3>
        {(prefRegion.exports || []).length ? (
          (prefRegion.exports || []).map(([id, date], i) => (
            <p key={i}>
              #{id} · {new Date(date).toLocaleString("zh-TW")}
            </p>
          ))
        ) : (
          <p>尚未儲存 .fga。</p>
        )}
        <p className="caption">
          介面語言 · 繁體中文
          <br />
          公開圖鑑與圖像 · Atlas Academy
        </p>
      </>,
    );
  }
  const app = {
    screen,
    dual,
    expanded,
    expand,
    activePlan,
    route,
    summary,
    region,
    catalog,
    player,
    choices,
    loading,
    selected,
    phaseData,
    result,
    compare,
    dirty,
    job,
    searchError,
    noScarce,
    setNoScarce,
    mystic,
    setMystic: (v) => {
      setMystic(v);
      setDirty(true);
    },
    regPrefs: prefRegion,
    rules,
    patchRules,
    pref,
    guard,
    toast,
    root,
    tab,
    go,
    sheet,
    closeSheet: () => open(null),
    committed,
    ensureCatalog,
    refresh,
    cancel,
    choose,
    solve,
    runCompare,
  };
  const onboarding = ready && !regionConfirmed;
  const nav =
    !onboarding &&
    ready &&
    !full &&
    (!route || dual) &&
    (!hideNav || screen.mode !== "P");

  const more = (
    <button
      className="overflow"
      aria-label="設定與紀錄"
      onClick={() => {
        if (!guard.current?.()) menu();
      }}
    >
      ⋯
    </button>
  );
  const backButton = (
    <button className="back" aria-label="返回" onClick={back}>
      ‹
    </button>
  );
  const compactNav = screen.compact && nav;
  const showHeader = !compactNav;
  const scroll = (e) => {
    const v = e.currentTarget,
      n = v.scrollTop;
    rememberScroll(v);
    if (screen.mode === "P" && !route) {
      const last = Number(v.dataset.last || 0);
      if (n > last + 8 && n + v.clientHeight < v.scrollHeight - 10) hide(true);
      else if (
        n < last - 4 ||
        n <= 8 ||
        n + v.clientHeight >= v.scrollHeight - 10
      )
        hide(false);
      v.dataset.last = String(n);
    }
  };
  const guardNav = (fn) => () => {
    if (!guard.current?.()) fn();
  };
  const showLeft = !full && (!route || dual);
  const showRight = !!route || dual;
  const rail = nav ? screen.rail : 0;
  const triple = screen.third && !!activePlan;
  if (!ready) {
    return (
      <div
        className={[
          "phone",
          responsive ? "adaptive" : "",
          screen.compact ? "compactWindow" : "",
        ].join(" ")}
        data-mode={screen.mode}
        style={{ "--rail": "0px", "--first": "0px", "--third": "0px" }}
      >
        <div className="regionGateLoading" role="status">
          載入中…
        </div>
      </div>
    );
  }
  if (onboarding) {
    return (
      <div
        className={[
          "phone",
          responsive ? "adaptive" : "",
          screen.compact ? "compactWindow" : "",
        ].join(" ")}
        data-mode={screen.mode}
        data-onboarding="true"
        style={{ "--rail": "0px", "--first": "0px", "--third": "0px" }}
      >
        <RegionGate
          initial={prefs.active}
          onConfirm={confirmInitialRegion}
        />
      </div>
    );
  }
  return (
    <Phone.Provider value={app}>
      <div
        className={[
          "phone",
          responsive ? "adaptive" : "",
          nav ? "withNav" : "",
          rail ? "sideNav" : "",
          dual ? "dual" : "",
          screen.compact ? "compactWindow" : "",
          screen.ime ? "keyboard" : "",
          screen.focusOnly ? "focusOnly" : "",
          triple ? "triple" : "",
          full ? "fullFlow" : "",
          full && screen.dual ? "splitFlow" : "",
        ].join(" ")}
        data-mode={screen.mode}
        data-page={page}
        data-route={name}
        style={{
          "--rail": rail + "px",
          "--first": screen.first + "px",
          "--third": triple ? "372px" : "0px",
        }}
      >
        {nav && (
          <nav aria-label="主導覽">
            {compactNav && (
              <button className="region" onClick={guardNav(regionSheet)}>
                {region} ⌄
              </button>
            )}
            {baseTabs.map(([id, icon, label]) => (
              <button
                key={id}
                aria-label={label}
                aria-current={page === id ? "page" : undefined}
                onClick={guardNav(() => tab(id))}
              >
                <b aria-hidden="true">{icon}</b>
                <span>
                  {label}
                  {id === "box" && player
                    ? unsure(player)
                      ? " •"
                      : " ✓"
                    : id === "quest" && selected
                      ? " ✓"
                      : id === "results"
                        ? job
                          ? " …"
                          : dirty
                            ? " •"
                            : ""
                        : ""}
                </span>
              </button>
            ))}
            {compactNav && (
              <button
                className="overflow"
                aria-label="設定與紀錄"
                onClick={guardNav(menu)}
              >
                ⋯
              </button>
            )}
          </nav>
        )}
        {showHeader && (
          <header className="appbar">
            {route && !dual ? (
              backButton
            ) : (
              <button className="region" onClick={guardNav(regionSheet)}>
                {region} ⌄
              </button>
            )}
            <h1>{titles[dual ? page : name]}</h1>
            {more}
          </header>
        )}
        <div className="panes">
          <main
            ref={content}
            hidden={!showLeft}
            data-view={page}
            onScroll={scroll}
          >
            <ErrorCard>
              {msg && (
                <>
                  {msg}{" "}
                  <button aria-label="關閉提示" onClick={() => setMsg("")}>
                    ×
                  </button>
                </>
              )}
            </ErrorCard>
            {page === "box" ? (
              <BoxHome />
            ) : page === "quest" ? (
              <QuestPage />
            ) : (
              <Results />
            )}
          </main>
          <main
            ref={right}
            hidden={!showRight}
            data-view={rightName}
            onScroll={scroll}
          >
            {dual && route && (
              <div className="line paneHeading">
                {backButton}
                <h3>{titles[name]}</h3>
              </div>
            )}
            {name === "manual" ? (
              <Manual />
            ) : rightName === "picker" && showRight ? (
              <Picker />
            ) : rightName === "questInfo" && dual ? (
              <QuestDetail />
            ) : name === "rule" ? (
              <RulePicker key={route.field || route.slot} {...route} />
            ) : activePlan ? (
              <Detail
                key={planIndex}
                p={activePlan}
                ctx={route?.ctx || result.request.context}
              />
            ) : name === "near" ? (
              <NearDetail {...route} />
            ) : route ? (
              <ImportPage
                key={name + (route.recovery?.id ?? "")}
                source={name}
                recovery={route.recovery}
                autoPick={route.autoPick}
              />
            ) : dual && page === "box" ? (
              <BoxHome summaryOnly />
            ) : dual && page === "results" ? (
              <p>選取陣容以檢視詳情。</p>
            ) : null}
          </main>
        </div>
        {snack && (
          <div role="status" className="snack">
            {snack.text}
            {snack.action && (
              <button
                onClick={() => {
                  const fn = snack.action;
                  setSnack(null);
                  fn();
                }}
              >
                復原
              </button>
            )}
          </div>
        )}
        <DialogSheet sheet={sheetState} close={() => open(null)} />
      </div>
    </Phone.Provider>
  );
}
const mount = document.getElementById("root");
if (mount) createRoot(mount).render(<App />);
