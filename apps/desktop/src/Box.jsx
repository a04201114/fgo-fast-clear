import React, { useEffect, useRef, useState } from "react";
import {
  Avatar,
  Choice,
  Empty,
  ErrorCard,
  Footer,
  SyncCard,
  usePhone,
} from "./ui.jsx";
import {
  classes,
  coreNumbers,
  inspectBox,
  presets,
  regions,
  unsure,
} from "./box-data.js";
import { call, pasteBytes, pickBytes, prepare, tap } from "./platform.js";

const how = "設置 → 資料 → 用戶資料 → 用戶資料(本地) →「另存新檔」";
export function BoxHome() {
  const a = usePhone(),
    p = a.player;
  return (
    <>
      <div className="pageTitle">
        <h2>我的 Box</h2>
        <p>
          {p
            ? "檢視養成資料，或更新這個服別的 Box。"
            : "匯入養成資料，找出你的周回陣容。"}
        </p>
      </div>
      {p && (
        <section className="panel">
          <div className="line">
            <h3>{a.region} Box</h3>
            <span className="chip">
              {
                {
                  Manual: "手動快選",
                  Toplogin: "toplogin",
                  ChaldeaV4: "Chaldea v4",
                }[p.origin]
              }
            </span>
          </div>
          <div className="metrics">
            {[
              ["從者", p.servants],
              ["禮裝", p.equips],
              ["素材", p.items],
            ].map(([k, v]) => (
              <div key={k}>
                <b>{Object.keys(v).length}</b>
                <small>{k}</small>
              </div>
            ))}
          </div>
          {unsure(p) > 0 && (
            <p className="assumed">假設練度 · {unsure(p)} 位從者</p>
          )}
        </section>
      )}
      <Choice
        featured
        icon="⇩"
        title="匯入 Chaldea 備份"
        detail="UserData v4 · 從者、禮裝與素材"
        onClick={() => a.go("chaldea")}
      />
      <Choice
        icon="▤"
        title="貼上 toplogin Response"
        detail="解析你自行提供的登入回應"
        onClick={() => a.go("toplogin")}
      />
      <Choice
        icon="✦"
        title="手動快選"
        detail="選核心拐與主攻手，批次設定練度"
        onClick={() => a.go("manual")}
      />
      <button
        className="textButton"
        onClick={() =>
          a.sheet(
            "如何取得 Box 資料",
            <>
              <h3>Chaldea 本地備份</h3>
              <p>{how}</p>
              <h3>toplogin Response</h3>
              <p>使用你已持有的 JSON 回應。匯入時只保留養成與庫存資料。</p>
            </>,
          )
        }
      >
        如何取得資料
      </button>
      <SyncCard />
      <p className="caption">Box 資料只在本機解析。</p>
      {p && (
        <Footer>
          <button className="primary" onClick={() => a.tab("quest")}>
            前往選關 →
          </button>
        </Footer>
      )}
    </>
  );
}

let nextDraft = 0;
export function ImportPage({ source }) {
  const a = usePhone(),
    ch = source === "chaldea";
  const raw = useRef(null),
    alive = useRef(true),
    activeId = useRef(0),
    generation = useRef(0);
  const [meta, setMeta] = useState(null),
    [idx, index] = useState(0),
    [preview, setPreview] = useState(null),
    [busy, working] = useState(""),
    [error, fail] = useState("");
  const dest =
    preview?.region || (ch ? meta?.accounts?.[idx]?.region : meta?.region) || a.region;
  function clear() {
    generation.current++;
    raw.current?.fill(0);
    raw.current = null;
    if (activeId.current)
      void call("discard_box", { id: activeId.current }).catch(() => {});
    activeId.current = 0;
    setMeta(null);
    setPreview(null);
    fail("");
  }
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      generation.current++;
      raw.current?.fill(0);
      raw.current = null;
      if (activeId.current)
        void call("discard_box", { id: activeId.current }).catch(() => {});
    };
  }, []);
  useEffect(() => {
    a.guard.current = () => {
      if (!raw.current && !preview && !busy) return false;
      a.sheet(
        "取消匯入？",
        <>
          <p>這次的內容會從記憶體清除。</p>
          <button
            className="primary"
            onClick={() => {
              a.closeSheet();
              clear();
              a.root();
            }}
          >
            取消匯入
          </button>
          <button onClick={a.closeSheet}>繼續匯入</button>
        </>,
      );
      return true;
    };
    return () => {
      a.guard.current = null;
    };
  }, [preview, busy, a]);
  function accept(bytes) {
    if (!bytes) return;
    try {
      const m = inspectBox(bytes, source);
      raw.current = bytes;
      setMeta({ ...m, size: bytes.length });
      index(m.index || 0);
    } catch (e) {
      bytes.fill(0);
      fail(e.message);
    }
  }
  async function obtain(fn) {
    clear();
    const version = generation.current;
    working("讀取中…");
    try {
      const bytes = await fn();
      if (alive.current && version === generation.current) accept(bytes);
      else bytes?.fill(0);
    } catch {
      if (alive.current) fail("無法讀取內容。請重新選檔或貼上。");
    } finally {
      if (alive.current) working("");
    }
  }
  async function verify() {
    const bytes = raw.current;
    if (!bytes || busy) return;
    const id = ++nextDraft,
      version = generation.current;
    activeId.current = id;
    working("確認圖鑑…");
    fail("");
    try {
      await a.ensureCatalog(dest);
      if (!alive.current || version !== generation.current) return;
      working("解析養成與庫存…");
      const draft = await prepare(bytes, dest, source, ch ? idx : null, id);
      if (!alive.current || version !== generation.current) {
        await call("discard_box", { id });
        return;
      }
      setPreview(draft);
      setMeta((m) => ({ ...m, preview: undefined }));
    } catch {
      if (alive.current)
        fail("無法完成驗證。請檢查網路、服別與養成欄位，再重新取得資料。");
    } finally {
      bytes.fill(0);
      raw.current = null;
      if (alive.current) working("");
    }
  }
  async function commit() {
    if (!preview || busy) return;
    working("寫入 Box…");
    try {
      const revision = await call("commit_box", { id: preview.id });
      activeId.current = 0;
      a.committed(preview.region, preview, revision);
    } catch {
      fail("Box 已變更或寫入失敗，請重新匯入。");
    } finally {
      if (alive.current) working("");
    }
  }
  const pick = () => obtain(() => pickBytes(ch ? ["json"] : ["json", "txt"]));
  return (
    <div
      onPaste={(e) => {
        if (ch || busy) return;
        e.preventDefault();
        const text = e.clipboardData.getData("text");
        clear();
        accept(new TextEncoder().encode(text));
      }}
    >
      <div className="pageTitle">
        <h2>{ch ? "Chaldea 備份" : "貼上登入回應"}</h2>
        <p>{ch ? how : "請貼上完整的 toplogin Response。預覽已遮蔽欄位值。"}</p>
      </div>
      {!ch && (
        <div className="line">
          <h3>唯讀預覽</h3>
          <button className="textButton" disabled={!!busy} onClick={clear}>
            清除
          </button>
        </div>
      )}
      {!ch && !preview && (
        <pre className="preview" tabIndex={0} aria-label="已遮蔽的回應預覽">
          {meta?.preview || "尚未貼上回應"}
        </pre>
      )}
      {meta && !preview && (
        <section className="panel">
          <strong className="success">
            ✓ {ch ? "Chaldea UserData v4" : "偵測到 toplogin 養成資料"}
          </strong>
          <p>
            {meta.size.toLocaleString()} bytes{!ch && " · 預覽前約 2 KB"}
          </p>
          {ch && (
            <label>
              選擇帳號
              <select
                value={idx}
                disabled={!!busy}
                onChange={(e) => index(Number(e.target.value))}
              >
                {meta.accounts.map((u) => (
                  <option key={u.index} value={u.index}>
                    帳號 {u.index + 1} · {regions[u.region]} · {u.count}{" "}
                    筆從者紀錄
                  </option>
                ))}
              </select>
            </label>
          )}
          {dest !== a.region && (
            <p className="warning">
              此備份是 {dest}，目前是 {a.region}。確認後將更新 {dest} Box。
            </p>
          )}
        </section>
      )}
      {preview && (
        <section className="panel">
          <h3>{dest} 匯入摘要</h3>
          <p>
            從者 {preview.servants} · 禮裝 {preview.equips} · 素材{" "}
            {preview.items}
          </p>
          <p>
            從者新增 {preview.added}、變更 {preview.changed}、移除{" "}
            {preview.removed}
          </p>
          {preview.previous && (
            <p className="warning">確認後將替換目前 Box，可在 10 秒內復原。</p>
          )}
          {ch && (
            <p className="assumed">Chaldea 未提供的等級會在試算中標示假設。</p>
          )}
        </section>
      )}
      <ErrorCard>{error}</ErrorCard>
      {!preview && (
        <button disabled={!!busy} onClick={pick}>
          {ch ? "選擇其他備份檔" : "從 .json 或 .txt 讀取"}
        </button>
      )}
      <Footer>
        <button
          className="primary"
          disabled={!!busy}
          onClick={
            preview
              ? commit
              : raw.current
                ? verify
                : ch
                  ? pick
                  : () => obtain(pasteBytes)
          }
        >
          {busy ||
            (preview
              ? preview.previous
                ? "確認覆蓋 Box"
                : "確認匯入 Box"
              : raw.current
                ? dest === a.region
                  ? "解析並匯入"
                  : "切到 " + dest + " 並匯入"
                : ch
                  ? "選擇 Chaldea JSON"
                  : "從剪貼簿貼上")}
        </button>
      </Footer>
    </div>
  );
}

export function Manual() {
  const a = usePhone(),
    units = a.choices?.servants || [],
    equips = a.choices?.equips || [];
  const [mode, tab] = useState("servant"),
    [q, query] = useState(""),
    [cl, setClass] = useState(""),
    [collapsed, collapse] = useState(false),
    [marked, mark] = useState([]),
    [roster, setRoster] = useState({}),
    [ces, setCes] = useState({}),
    [err, fail] = useState(""),
    [busy, working] = useState(false);
  const preset = useRef(1),
    np = useRef(1),
    timer = useRef(null),
    long = useRef(false);
  const core = coreNumbers
    .map((n) => units.find((s) => s.collectionNo === n))
    .filter(Boolean);
  const candidates = (mode === "servant" ? units : equips).filter(
    (s) =>
      (!cl ||
        mode === "ce" ||
        (cl === "extra" ? !classes[s.className] : s.className === cl)) &&
      (!q ||
        (s.name + " " + s.id + " " + s.collectionNo)
          .toLowerCase()
          .includes(q.toLowerCase())),
  );
  const [limit, more] = useState(60);
  useEffect(() => {
    more(60);
  }, [cl, q, mode]);
  useEffect(() => () => clearTimeout(timer.current), []);
  function assign(ids, p, n) {
    setRoster((old) => {
      const next = { ...old };
      ids.forEach((id) => {
        next[id] = { preset: p, np: n };
      });
      return next;
    });
  }
  function adjust(ids) {
    if (!ids.length) return;
    a.sheet(
      "設定主攻手練度",
      <Training
        initial={roster[ids[0]] || { preset: preset.current, np: np.current }}
        onApply={(p, n) => {
          preset.current = p;
          np.current = n;
          assign(ids, p, n);
          mark([]);
          a.closeSheet();
          tap();
        }}
      />,
    );
  }
  function toggle(id) {
    mark((list) =>
      list.includes(id) ? list.filter((x) => x !== id) : [...list, id],
    );
  }
  function gear(x) {
    a.sheet(
      "設定 " + x.name,
      <Gear
        initial={ces[x.id] || { count: 1, mlb: false }}
        save={(v) => {
          setCes((old) => ({ ...old, [x.id]: v }));
          a.closeSheet();
        }}
      />,
    );
  }
  async function finish() {
    if (marked.length) {
      adjust(marked);
      return;
    }
    const servants = Object.entries(roster).map(([id, v]) => {
      const p = presets[v.preset];
      return {
        id: +id,
        copy: "svt-" + id,
        level: p.level,
        np_level: v.np,
        skills: p.skill ? [p.skill, p.skill, p.skill] : [],
        ascension: p.level == null ? null : p.level === 1 ? 0 : 4,
      };
    });
    const items = Object.entries(ces).flatMap(([id, v]) =>
      Array.from({ length: v.count }, (_, i) => ({
        id: +id,
        copy: "ce-" + id + "-" + i,
        level: 1,
        limit_count: v.mlb ? 4 : 0,
      })),
    );
    working(true);
    fail("");
    const id = ++nextDraft,
      bytes = new TextEncoder().encode(
        JSON.stringify({ servants, equips: items }),
      );
    try {
      const draft = await prepare(bytes, a.region, "manual", null, id);
      a.sheet(
        "確認手動 Box",
        <>
          <p>
            從者 {draft.servants} 位、禮裝 {draft.equips} 張。新增 {draft.added}
            、變更 {draft.changed}、移除 {draft.removed} 位從者。
          </p>
          <button
            className="primary"
            onClick={async (e) => {
              e.currentTarget.disabled = true;
              try {
                const rev = await call("commit_box", { id });
                a.closeSheet();
                a.committed(a.region, draft, rev);
              } catch {
                a.closeSheet();
                fail("Box 已變更，請再試一次。");
              }
            }}
          >
            {draft.previous ? "確認覆蓋 Box" : "儲存手動 Box"}
          </button>
        </>,
      );
    } catch {
      fail("無法驗證手動 Box，請檢查圖鑑與練度。");
    } finally {
      bytes.fill(0);
      working(false);
    }
  }
  return (
    <>
      <div className="pageTitle">
        <h2>手動快選</h2>
      </div>
      {!units.length ? (
        <SyncCard />
      ) : (
        <>
          <section className={"corePanel " + (collapsed ? "compact" : "")}>
            <div className="line">
              <h3>核心拐</h3>
              <button onClick={() => collapse(!collapsed)}>
                {collapsed ? "展開" : "收合"}
              </button>
            </div>
            <div className="rail">
              {core.map((s) => (
                <button
                  className={roster[s.id] ? "selected" : ""}
                  key={s.id}
                  onPointerDown={() => {
                    long.current = false;
                    timer.current = setTimeout(() => {
                      long.current = true;
                      tap();
                      adjust([s.id]);
                    }, 550);
                  }}
                  onPointerUp={() => clearTimeout(timer.current)}
                  onPointerCancel={() => clearTimeout(timer.current)}
                  onClick={() => {
                    if (long.current) return;
                    if (roster[s.id]) {
                      setRoster((o) => {
                        const n = { ...o };
                        delete n[s.id];
                        return n;
                      });
                    } else assign([s.id], 1, 1);
                    tap();
                  }}
                >
                  <Avatar unit={s} region={a.region} />
                  {!collapsed && <small>{s.name}</small>}
                  {roster[s.id] && <b>✓</b>}
                </button>
              ))}
            </div>
          </section>
          <div className="segments">
            {[
              ["servant", "主攻手"],
              ["ce", "禮裝"],
            ].map(([v, t]) => (
              <button key={v} aria-pressed={mode === v} onClick={() => tab(v)}>
                {t}
              </button>
            ))}
          </div>
          <input
            className="search"
            aria-label="搜尋圖鑑"
            placeholder="搜尋名稱或圖鑑編號"
            value={q}
            onChange={(e) => query(e.target.value)}
          />
          {mode === "servant" && (
            <div className="rail">
              {Object.entries({ "": "全部", ...classes, extra: "Ex" }).map(
                ([v, t]) => (
                  <button
                    key={v}
                    aria-pressed={cl === v}
                    onClick={() => setClass(v)}
                  >
                    {t}
                  </button>
                ),
              )}
            </div>
          )}
          <div className="unitGrid">
            {candidates.slice(0, limit).map((s) => {
              const owned = mode === "ce" ? ces[s.id]?.count : roster[s.id];
              return (
                <button
                  key={s.id}
                  className={marked.includes(s.id) || owned ? "selected" : ""}
                  onClick={() => (mode === "ce" ? gear(s) : toggle(s.id))}
                  aria-label={s.name + (owned ? " 已設定" : "")}
                >
                  <Avatar unit={s} ce={mode === "ce"} region={a.region} />
                  <small>{s.name}</small>
                  {owned && (
                    <b className="badge">
                      {mode === "ce" ? "×" + owned : "NP" + owned.np}
                    </b>
                  )}
                  {marked.includes(s.id) && <b>✓</b>}
                </button>
              );
            })}
          </div>
          {limit < candidates.length && (
            <button onClick={() => more(limit + 60)}>顯示更多</button>
          )}
          {marked.length > 0 && (
            <button
              onClick={() => {
                setRoster((o) =>
                  Object.fromEntries(
                    Object.entries(o).filter(([k]) => !marked.includes(+k)),
                  ),
                );
                mark([]);
              }}
            >
              移除所選從者
            </button>
          )}
        </>
      )}
      <ErrorCard>{err}</ErrorCard>
      <Footer>
        <button
          className="primary"
          disabled={busy || !units.length}
          onClick={finish}
        >
          {marked.length
            ? "設定所選 " + marked.length + " 位的練度與寶具"
            : busy
              ? "驗證中…"
              : "儲存手動 Box · " + Object.keys(roster).length + " 位從者"}
        </button>
      </Footer>
    </>
  );
}
function Training({ initial, onApply }) {
  const [p, setP] = useState(initial.preset),
    [n, setN] = useState(initial.np);
  return (
    <>
      <label>
        預設練度
        <select value={p} onChange={(e) => setP(+e.target.value)}>
          {presets.map((s, i) => (
            <option key={i} value={i}>
              {s.label}
              {s.level
                ? " · Lv." +
                  s.level +
                  " / " +
                  [s.skill, s.skill, s.skill].join("/")
                : " · 標示假設"}
            </option>
          ))}
        </select>
      </label>
      <label>
        寶具等級
        <select value={n} onChange={(e) => setN(+e.target.value)}>
          {[1, 2, 3, 4, 5].map((x) => (
            <option value={x} key={x}>
              NP{x}
            </option>
          ))}
        </select>
      </label>
      <button className="primary" onClick={() => onApply(p, n)}>
        套用練度
      </button>
    </>
  );
}
function Gear({ initial, save }) {
  const [qty, update] = useState(initial.count),
    [mlb, setMlb] = useState(initial.mlb);
  return (
    <>
      <label>
        張數
        <select value={qty} onChange={(e) => update(+e.target.value)}>
          {[0, 1, 2, 3, 4, 5, 6].map((n) => (
            <option key={n}>{n}</option>
          ))}
        </select>
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={mlb}
          onChange={(e) => setMlb(e.target.checked)}
        />
        滿破
      </label>
      <button className="primary" onClick={() => save({ count: qty, mlb })}>
        套用
      </button>
    </>
  );
}
