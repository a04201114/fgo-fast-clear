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
  byteLimit,
  coreNumbers,
  inspectBox,
  presets,
  regions,
  unsure,
} from "./box-data.js";
import {
  fallbacks,
  importState,
  importErrors,
  importReason,
} from "./layout.js";
import {
  android,
  saveBox,
  call,
  pasteBytes,
  pickBytes,
  prepare,
  tap,
} from "./platform.js";

const how = "設置 → 資料 → 用戶資料 → 用戶資料(本地) →「另存新檔」";
export function BoxHome({ summaryOnly = false }) {
  const a = usePhone(),
    p = a.player;
  const summary = a.summary;
  if (summaryOnly)
    return (
      <>
        <div className="pageTitle">
          <h2>{p ? "Box 摘要" : "選擇本機資料"}</h2>
        </div>
        {p ? (
          <section className="panel">
            <h3>
              {a.region} · {Object.keys(p.servants).length} 位從者
            </h3>
            <p>
              禮裝 {Object.keys(p.equips).length} · 素材{" "}
              {Object.keys(p.items).length}
            </p>
            {summary && (
              <p className="success">
                新增 {summary.added}、變更 {summary.changed}、移除{" "}
                {summary.removed} 位從者
              </p>
            )}
          </section>
        ) : (
          <>
            <p>{how}</p>
            <button
              className="primary"
              onClick={() => a.go("chaldea", { autoPick: true })}
            >
              選擇 Chaldea 備份
            </button>
          </>
        )}
        <p>
          可從電腦版匯出去識別 Box
          JSON，轉移到手機後選取檔案。請勿分享原始登入資料。
        </p>
        <SyncCard />
      </>
    );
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
                  Portable: "去識別 Box",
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
      {summary && (
        <p role="status" data-step="S5" className="success">
          {summary.previous === summary.revision
            ? "資料相同，已保留原版本"
            : "已完成匯入"}{" "}
          · 新增 {summary.added}、變更 {summary.changed}、移除 {summary.removed}
        </p>
      )}
      <p className="caption">
        僅接受自行提供的本機 JSON（上限 128 MiB）。不擷取流量，不上傳 Box。5
        分鐘後自動停止。
      </p>
      <Choice
        icon="⇄"
        title="匯入去識別 Box"
        detail="電腦版匯出的 Box JSON v1"
        onClick={() => a.go("portable")}
      />
      {!android && p && (
        <button
          onClick={async () => {
            try {
              if (await saveBox(a.region)) a.toast("已匯出去識別 Box JSON");
            } catch {
              a.toast("匯出失敗，請重新選擇儲存位置");
            }
          }}
        >
          匯出去識別 Box JSON
        </button>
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
      {!a.dual && <SyncCard />}
      {p && !a.route && (
        <Footer>
          <button className="primary" onClick={() => a.tab("quest")}>
            前往選關 →
          </button>
        </Footer>
      )}
    </>
  );
}

const discard = (id) =>
  id ? call("discard_box", { id }).catch(() => {}) : Promise.resolve();
export function ImportPage({ source, recovery, autoPick }) {
  const a = usePhone(),
    ch = source === "chaldea",
    paste = source === "toplogin";
  const session = useRef(null),
    heading = useRef(null);
  const [meta, setMeta] = useState(recovery?.meta),
    [idx, index] = useState(recovery?.meta?.index || 0),
    [preview, setPreview] = useState(recovery?.preview),
    [busy, work] = useState(""),
    [error, fail] = useState(""),
    [detail, setDetail] = useState("");
  const dest =
    preview?.region ||
    (ch ? meta?.accounts?.[idx]?.region : meta?.region) ||
    a.region;
  const state = importState({ busy, error, meta, preview });
  function dispose() {
    const current = session.current;
    session.current = null;

    if (!current) return Promise.resolve();
    current.controller.abort();
    clearTimeout(current.timer);
    clearTimeout(current.poll);
    return discard(current.id);
  }
  function clear(reason = "", reasonDetail = "") {
    const done = dispose();
    setMeta(null);
    setPreview(null);
    fail(reason);
    setDetail(reasonDetail);
    work("");
    return done;
  }
  function create(ttl = 300000, id = null) {
    const s = { id, controller: new AbortController() };
    session.current = s;
    s.timer = setTimeout(() => {
      if (session.current === s) clear("E4");
    }, ttl);
    return s;
  }
  const pick = () => obtain("file");
  async function obtain(kind, text) {
    if (busy) return;
    const done = clear();
    const s = create();
    work("read");
    let bytes;
    try {
      await done;
      if (s !== session.current) return;
      s.id = await call("begin_box", { format: source });
      if (s !== session.current) {
        await discard(s.id);
        return;
      }
      let m;
      if (kind === "file" && android) {
        m = await call("pick_document", { id: s.id });
      } else {
        bytes =
          kind === "file"
            ? await pickBytes(
                ch || !paste ? ["json"] : ["json", "txt"],
                s.controller.signal,
              )
            : kind === "clipboard"
              ? await pasteBytes()
              : new TextEncoder().encode(text);
        if (bytes && s === session.current) {
          try {
            m = { ...inspectBox(bytes, source), size: bytes.length };
            await prepare(bytes, a.region, source, null, s.id, true);
          } catch (e) {
            if (s === session.current) {
              const info = importReason(
                String(e),
                a.region,
                regions[a.region],
              );
              await clear("E5", info);
            }
            return;
          }
        }
      }
      if (s !== session.current) return;
      if (!m) {
        await clear();
        return;
      }

      setMeta(m);
      index(m.index || 0);
      work("");
    } catch (e) {
      if (session.current === s) {
        const raw = String(e);
        const info = importReason(raw, dest, regions[dest]);
        await clear(raw === "E5" || info ? "E5" : "E3", info);
      }
    } finally {
      bytes?.fill(0);
    }
  }
  useEffect(() => {
    if (autoPick) pick();
    if (recovery) {
      const s = create(recovery.remaining, recovery.id);
      if (!recovery.preview && !recovery.meta) {
        if (!recovery.parsing && !recovery.reading) clear("E3");
        else {
          work(recovery.reading ? "read" : "verify");
          async function reconnect() {
            const status = await call("box_status").catch(() => null);
            if (session.current !== s) return;
            if (status?.id !== s.id) clear("E5");
            else if (status.meta) {
              setMeta(status.meta);
              index(status.meta.index || 0);
              work("");
            } else if (status.preview) {
              setPreview(status.preview);
              work("");
            } else s.poll = setTimeout(reconnect, 300);
          }
          reconnect();
        }
      }
    }
    return () => {
      void dispose();
    };
  }, []);
  useEffect(() => {
    if (error) heading.current?.focus();
  }, [error]);
  useEffect(() => {
    a.guard.current = () => {
      if (!session.current) return false;
      if (busy === "commit") return true;
      a.sheet(
        "停止匯入？",
        <>
          <p>本次未儲存的資料將清除。</p>
          <button
            className="primary"
            onClick={async () => {
              await clear();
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
  }, [a, busy]);
  async function verify() {
    const s = session.current;
    if (!s || busy || !meta) return;
    work("verify");
    try {
      try {
        await a.ensureCatalog(dest);
      } catch {
        if (session.current === s) {
          clear("E5", importReason("E_CATALOG_SYNC", dest, regions[dest]));
        }
        return;
      }
      if (session.current !== s) return;
      const draft = await prepare(null, dest, source, ch ? idx : null, s.id);
      if (session.current !== s) return;

      setMeta(null);
      setPreview(draft);
      setDetail("");
      work("");
    } catch (e) {
      if (session.current === s) {
        clear("E5", importReason(String(e), dest, regions[dest]));
      }
    }
  }
  async function commit() {
    const s = session.current;
    if (!s || !preview || busy || s.committing) return;
    s.committing = true;
    work("commit");
    try {
      const revision = await call("commit_box", { id: s.id });
      if (session.current === s) {
        dispose();
        a.committed(preview.region, preview, revision);
      }
    } catch {
      if (session.current === s) clear("E5");
    }
  }
  const labels = {
    read: "讀取中…",
    verify: "驗證圖鑑與養成…",
    commit: "寫入 Box…",
  };
  return (
    <div
      className={paste && a.screen.dual ? "pasteGrid" : "importFlow"}
      data-step={state}
      onPaste={(e) => {
        e.preventDefault();
        if (!paste || busy) return;
        const text = e.clipboardData.getData("text");
        if (text.length > byteLimit) {
          clear("E5");
          return;
        }
        if (text.length > 1024) e.target.blur();
        obtain("manual", text);
      }}
    >
      <div className="importInfo">
        <div className="line">
          <h3>
            {recovery?.format === "manual"
              ? "手動快選"
              : ch
                ? "Chaldea 備份"
                : paste
                  ? "貼上 toplogin"
                  : "去識別 Box v1"}
          </h3>
          {(busy || meta || preview) && (
            <button disabled={busy === "commit"} onClick={() => clear()}>
              {busy ? "停止" : "清除"}
            </button>
          )}
        </div>
        <p role="status">
          {labels[busy] ||
            (preview
              ? "驗證完成，請核對摘要"
              : error
                ? "匯入已停止"
                : meta
                  ? "已讀取，請確認服別"
                  : ch
                    ? how
                    : paste
                      ? "僅貼上已持有的 JSON。預覽會遮蔽欄位值。"
                      : "選擇電腦版匯出的 Box JSON。")}
        </p>
        {error && (
          <section className="error" role="alert">
            <h3 tabIndex={-1} ref={heading}>
              {importErrors[error]}
            </h3>
            {detail && <p>{detail}</p>}
            {fallbacks.map((method) => (
              <button
                key={method}
                className={method === "chaldea" ? "primary" : ""}
                onClick={() => {
                  if (source === method) {
                    clear();
                    if (ch) pick();
                  } else a.go(method, { autoPick: method === "chaldea" });
                }}
              >
                {method === "chaldea" ? "改用 Chaldea 匯入" : "貼上 toplogin"}
              </button>
            ))}
          </section>
        )}
        {paste && !preview && !busy && (
          <>
            <button onClick={pick}>從檔案讀取</button>
            <input
              aria-label="手動貼上 toplogin"
              autoComplete="off"
              spellCheck={false}
              enterKeyHint="done"
              placeholder="長按 → 貼上"
              value=""
              onChange={() => {}}
            />
          </>
        )}
        {meta && (
          <section className="panel">
            <strong className="success">
              ✓ 已讀取 {meta.size.toLocaleString()} bytes
            </strong>
            {ch && (
              <label>
                選擇帳號
                <select
                  value={idx}
                  disabled={!!busy}
                  onChange={(e) => index(+e.target.value)}
                >
                  {meta.accounts.map((u) => (
                    <option key={u.index} value={u.index}>
                      帳號 {u.index + 1} · {regions[u.region]} · {u.count}{" "}
                      筆從者
                    </option>
                  ))}
                </select>
              </label>
            )}
            {dest !== a.region && (
              <p className="warning">
                檔案為 {dest}，目前為 {a.region}。確認後將切換服別。
              </p>
            )}
            <button disabled={!!busy} onClick={pick}>
              重新選檔
            </button>
          </section>
        )}
      </div>
      {paste && !preview && (
        <pre className="preview" tabIndex={0} aria-label="唯讀預覽">
          {meta?.preview || "尚未貼上回應"}
        </pre>
      )}
      {preview && (
        <section className="panel">
          <h3>{dest} 匯入摘要</h3>
          <p>
            從者 {preview.servants} · 禮裝 {preview.equips} · 素材{" "}
            {preview.items}
          </p>
          <p>
            新增 {preview.added}、變更 {preview.changed}、移除 {preview.removed}{" "}
            位從者
          </p>
          {preview.previous && (
            <p className="warning">
              確認後將替換目前 Box，可在 10 秒內復原。相同資料不重複寫入。
            </p>
          )}
          {ch && <p className="assumed">未提供的等級會標示假設。</p>}
        </section>
      )}
      <Footer>
        <button
          className="primary"
          disabled={!!busy}
          onClick={
            preview
              ? commit
              : meta
                ? verify
                : paste
                  ? () => obtain("clipboard")
                  : pick
          }
        >
          {labels[busy] ||
            (preview
              ? preview.previous
                ? "確認覆蓋 Box"
                : "確認匯入 Box"
              : meta
                ? dest === a.region
                  ? "解析並匯入"
                  : "切到 " + dest + " 並匯入"
                : paste
                  ? "從剪貼簿貼上"
                  : ch
                    ? "選擇 Chaldea JSON"
                    : "選擇 Box JSON")}
        </button>
      </Footer>
    </div>
  );
}

function ManualConfirm({ id, children }) {
  useEffect(
    () => () => {
      void discard(id);
    },
    [id],
  );
  return children;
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
  const manual = useRef({ alive: true, id: null });
  useEffect(
    () => () => {
      manual.current.alive = false;
      void discard(manual.current.id);
    },
    [],
  );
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
    const bytes = new TextEncoder().encode(
      JSON.stringify({ servants, equips: items }),
    );
    try {
      const id = await call("begin_box", { format: "manual" });
      manual.current.id = id;
      if (!manual.current.alive) {
        await discard(id);
        return;
      }
      const draft = await prepare(bytes, a.region, "manual", null, id);
      if (!manual.current.alive) {
        await discard(id);
        return;
      }
      a.sheet(
        "確認手動 Box",
        <ManualConfirm id={id}>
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
        </ManualConfirm>,
      );
    } catch {
      void discard(manual.current.id);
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
                  onContextMenu={(e) => {
                    e.preventDefault();
                    clearTimeout(timer.current);
                    adjust([s.id]);
                  }}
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
