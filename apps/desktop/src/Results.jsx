import { parallelWaves } from "./layout.js";
import React, { useEffect, useState, useRef } from "react";
import { Avatar, Empty, ErrorCard, Footer, Section, usePhone } from "./ui.jsx";
import { android, call, copyText, saveFga } from "./platform.js";
import { Materials } from "./Quests.jsx";

const sec = (n) => Number(n).toFixed(1);
const deficit = (d) =>
  d?.kind === "enemy_hp"
    ? "敵方剩餘 " + d.remaining.toLocaleString() + " HP"
    : d?.kind === "gauge"
      ? "位置 " + d.seat + " 缺 " + (d.missing / 100).toFixed(2) + "% NP"
      : "尚差 " + (d?.remaining ?? "—") + " 波";
const rankLabel = (r) =>
  r.zero_random
    ? "✓ 零隨機 · 夜刷穩過"
    : r.evidence.face_cards
      ? "⚠ 需補刀 · 風險未量化"
      : r.evidence.assumptions.length
        ? "◇ 含假設練度"
        : "◇ 條件式通關";
function comparisonTitle(c) {
  if (!c?.five || !c?.six) return "比較 5 與 6 加成";
  const d = c.five_minus_six_seconds;
  return d === 0
    ? "5 與 6 加成同速"
    : (d < 0 ? "5" : "6") + " 加成快 " + sec(Math.abs(d)) + " 秒";
}
const planInput = (ctx, p) => ({
  context: ctx,
  party: p.party,
  script: p.script,
});
async function command(ctx, p) {
  const c = await call("export_autoskill", { request: planInput(ctx, p) });
  await copyText(c);
}
function Team({ party }) {
  const a = usePhone();
  return (
    <div className="team" aria-label="隊伍依前排與後排排列">
      {party.slots.map((m, i) => {
        const owned = m?.unit?.source === "owned",
          id = owned
            ? a.player?.servants[m.unit.copy]?.card.id
            : m?.unit?.servant?.card.id;
        const u = a.choices?.servants?.find((s) => s.id === id);
        return (
          <div
            key={i}
            className={i === 3 ? "rear" : ""}
            title={u?.name || "空位"}
          >
            <Avatar unit={u} region={a.region} />
            {m && !owned && <small>助</small>}
          </div>
        );
      })}
    </div>
  );
}
export function Results() {
  const a = usePhone(),
    res = a.result?.data,
    ctx = a.result?.request.context;
  const [mode, setMode] = useState("plans"),
    [sort, order] = useState("seconds"),
    [zero, z] = useState(false),
    [spells, spell] = useState(false),
    [owned, own] = useState(false);
  const plans = (res?.plans || [])
    .filter(
      (p) =>
        (!zero || p.replay.zero_random) &&
        (!spells || !p.replay.spells_used) &&
        (!owned || !p.replay.evidence.assumptions.length),
    )
    .slice()
    .sort((x, y) =>
      sort === "bonus"
        ? y.bonuses.event_slots - x.bonuses.event_slots ||
          x.replay.seconds - y.replay.seconds
        : sort === "assumed"
          ? x.replay.evidence.assumptions.length -
              y.replay.evidence.assumptions.length ||
            x.replay.seconds - y.replay.seconds
          : x.replay.seconds - y.replay.seconds,
    );
  async function quick(p) {
    try {
      await command(ctx, p);
      a.toast(
        "已複製 ✓" + (p.replay.evidence.face_cards ? " · 此方案需補刀" : ""),
      );
    } catch {
      a.toast("此方案無法產生技能指令");
    }
  }
  return (
    <>
      <div className="pageTitle">
        <h2>周回結果</h2>
        <p>{a.selected?.name || "選定關卡並完成試算後，可查看陣容與匯出。"}</p>
      </div>
      {a.job && (
        <section role="status" className="panel">
          <div className="line">
            <span className="spinner" />
            背景試算中 <button onClick={a.cancel}>取消試算</button>
          </div>
        </section>
      )}
      {a.searchError && <ErrorCard>{a.searchError}</ErrorCard>}
      {a.dirty && res && (
        <p className="warning">這是上次試算的結果。條件已變更。</p>
      )}
      {!res ? (
        <>
          <Empty title={a.job ? "正在搜尋陣容" : "尚無試算結果"}>
            {a.job
              ? "可以切換頁籤，或取消這次搜尋。"
              : "可從關卡頁指定目標與加成條件。"}
          </Empty>
          <button onClick={() => a.tab("quest")}>前往選關</button>
        </>
      ) : (
        <>
          <section className="panel">
            <div className="line">
              <div>
                <small>最快預估周回</small>
                <div className="time">
                  {res.plans.length ? sec(res.plans[0].replay.seconds) : "—"}{" "}
                  <small>秒</small>
                </div>
              </div>
              <strong>{res.plans.length} 組</strong>
            </div>
            <p className="caption">
              搜尋 {res.stats.parties} 組隊伍 · 重播 {res.stats.replayed} 次
              {res.stats.budget_reached ? " · 已達搜尋預算" : ""}
            </p>
          </section>
          <div className="segments">
            <button
              aria-pressed={mode === "plans"}
              onClick={() => setMode("plans")}
            >
              陣容
            </button>
            <button
              aria-pressed={mode === "near"}
              onClick={() => setMode("near")}
            >
              差一點點 / 養成 ({res.near.length})
            </button>
          </div>
          {mode === "plans" ? (
            <>
              <div className="rail">
                {[
                  ["零隨機", zero, z],
                  ["不需令咒", spells, spell],
                  ["現在就能打", owned, own],
                ].map(([label, on, set]) => (
                  <button
                    key={label}
                    aria-pressed={on}
                    onClick={() => set(!on)}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <label>
                排序
                <select value={sort} onChange={(e) => order(e.target.value)}>
                  <option value="seconds">預估秒數</option>
                  <option value="bonus">加成最多</option>
                  <option value="assumed">假設最少</option>
                </select>
              </label>
              {plans.map((p, i) => (
                <article
                  className={
                    "resultCard " +
                    (i === 0 ? "first" : "") +
                    (a.activePlan === p ? " selectedPlan" : "")
                  }
                  key={i}
                >
                  <button
                    className="cardMain"
                    onClick={() => a.go("detail", { p, ctx })}
                  >
                    <small>陣容 #{i + 1}</small>
                    <strong className="time">
                      {sec(p.replay.seconds)} <small>秒</small>
                    </strong>
                    <Team party={p.party} />
                    <span>
                      {rankLabel(p.replay)} · Cost {p.bonuses.cost ?? "未知"}
                    </span>
                  </button>
                  <div className="line">
                    <button
                      onClick={() => a.sheet("跨加成比較", <Comparison />)}
                    >
                      {comparisonTitle(a.compare)} ›
                    </button>
                    <button onClick={() => quick(p)}>複製指令</button>
                  </div>
                </article>
              ))}
              {!plans.length && (
                <Empty
                  title={
                    res.plans.length
                      ? "沒有符合篩選的陣容"
                      : res.stats.budget_reached
                        ? "搜尋預算內未找到通關方案"
                        : "未找到可通關的陣容"
                  }
                >
                  {res.stats.diagnostics.slice(0, 3).join(" · ") ||
                    "可檢視差一點點的陣容，或調整加成與 Cost。"}
                </Empty>
              )}
            </>
          ) : (
            <>
              <button
                aria-pressed={a.noScarce}
                onClick={() => a.setNoScarce(!a.noScarce)}
              >
                排除需要稀缺資源的養成方案
              </button>
              {!res.near.length && <Empty title="沒有接近通關的候選" />}
              {res.near.map((n, i) => (
                <button
                  className="choice"
                  key={i}
                  onClick={() => a.go("near", { candidate: n, ctx })}
                >
                  <span aria-hidden="true" className="choiceIcon">
                    △
                  </span>
                  <span>
                    <strong>差一點點 · #{i + 1}</strong>
                    <small>{deficit(n.deficit)}</small>
                  </span>
                  <b>›</b>
                </button>
              ))}
            </>
          )}
          {!res.plans.length && (
            <button
              onClick={() => {
                a.patchRules({ event_slots: 0, max_cost: null });
                a.tab("quest");
              }}
            >
              放寬加成與 Cost
            </button>
          )}
          <button onClick={() => a.sheet("跨加成比較", <Comparison />)}>
            比較 5 與 6 加成
          </button>
        </>
      )}
    </>
  );
}
export function Comparison() {
  const a = usePhone(),
    [c, set] = useState(a.compare),
    [err, fail] = useState("");
  useEffect(() => {
    let live = true;
    if (!c && a.result) {
      a.runCompare()
        .then((x) => {
          if (live) set(x);
        })
        .catch((e) => {
          if (live) fail(String(e));
        });
    }
    return () => {
      live = false;
    };
  }, []);
  if (err) return <ErrorCard>{err}</ErrorCard>;
  if (!c) return <p role="status">正在分別搜尋 5 與 6 加成…</p>;
  const speed = c.five_minus_six_runs_per_hour;
  return (
    <>
      <h3>{comparisonTitle(c)}</h3>
      <table>
        <thead>
          <tr>
            <th>指標</th>
            <th>5 加成</th>
            <th>6 加成</th>
          </tr>
        </thead>
        <tbody>
          {[
            ["預估秒數", (p) => sec(p.replay.seconds)],
            [
              "每小時場數",
              (p) =>
                p.replay.runs_per_hour == null
                  ? "未知"
                  : sec(p.replay.runs_per_hour),
            ],
            ["每場掉落加成", (p) => p.bonuses.event_drop],
          ].map(([k, get]) => (
            <tr key={k}>
              <th>{k}</th>
              {[c.five, c.six].map((p, i) => (
                <td key={i}>{p ? get(p) : "無解"}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <p>
        {speed == null
          ? "至少一種條件未找到可比較陣容。"
          : speed === 0
            ? "兩種加成每小時可打相同場數。"
            : (speed > 0 ? "5" : "6") +
              " 加成每小時多 " +
              sec(Math.abs(speed)) +
              " 場。"}
      </p>
      {c.budget_reached && <p className="warning">搜尋已達預算。</p>}
      {[
        [5, c.five],
        [6, c.six],
      ].map(
        ([n, p]) =>
          p && (
            <button
              key={n}
              onClick={() => {
                a.closeSheet();
                const ctx = a.result.request.context;
                a.go("detail", {
                  p,
                  ctx: { ...ctx, rules: { ...ctx.rules, event_slots: n } },
                });
              }}
            >
              查看 {n} 加成最快陣容
            </button>
          ),
      )}
    </>
  );
}
function actionName(x) {
  if (x.kind === "skill")
    return (
      "位置 " +
      x.seat +
      " · S" +
      x.skill +
      (x.targets?.length ? " → " + x.targets.join("、") : "")
    );
  return (
    {
      np: "位置 " + x.seat + " · 寶具",
      master: "御主技能 S" + x.skill + (x.target ? " → " + x.target : ""),
      swap: "換人 · 前 " + x.front + " ↔ 後 " + x.back,
      spell: "令咒 · 位置 " + x.seat,
      target: "選敵 " + x.enemy,
      cards_before: "寶具前補卡 " + x.count,
      face_cards: "普通攻擊 " + x.count,
      no_op: "略過",
    }[x.kind] || x.kind
  );
}
export function Detail({ p, ctx }) {
  const a = usePhone(),
    r = p.replay,
    [deleted, show] = useState(true),
    [copied, setCopied] = useState(false),
    [highlight, light] = useState(null);
  const area = useRef(null);
  const [parallel, columns] = useState(false);
  const pinned = a.screen.third && !a.expanded;
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) =>
      columns(parallelWaves(entry.target.clientWidth)),
    );
    observer.observe(area.current);
    return () => observer.disconnect();
  }, []);
  const waves = [...new Set(p.script.turns.map((t) => t.wave))];
  function exportSheet(wave) {
    if (pinned) {
      light(wave);
      document.querySelector(".exportColumn")?.focus();
      return;
    }
    a.sheet(
      "匯出 FGA",
      <ExportPanel
        p={p}
        ctx={ctx}
        wave={wave}
        jump={(w) => {
          light(w);
          a.closeSheet();
          requestAnimationFrame(() =>
            document.getElementById("wave-" + w)?.scrollIntoView(),
          );
        }}
      />,
    );
  }
  return (
    <>
      <div className="pageTitle">
        {!(a.dual && a.route) && <h2>陣容詳情</h2>}
        <p>{rankLabel(r)}</p>
      </div>
      <section className="panel">
        <strong className="time">
          {sec(r.seconds)} <small>秒</small>
        </strong>
        <Team party={p.party} />
        <p>
          {p.bonuses.event_slots} 加成 · Cost {p.bonuses.cost ?? "未知"} · 令咒{" "}
          {r.spells_used} 畫
        </p>
      </section>
      {(r.evidence.assumptions.length > 0 ||
        r.evidence.uncertainties.length > 0) && (
        <Section title="試算假設" summary="檢視">
          <ul>
            {[...r.evidence.assumptions, ...r.evidence.uncertainties].map(
              (t) => (
                <li key={t}>{t}</li>
              ),
            )}
          </ul>
        </Section>
      )}
      <Section title="跨加成比較" summary={comparisonTitle(a.compare)}>
        <button onClick={() => a.sheet("跨加成比較", <Comparison />)}>
          檢視比較表
        </button>
      </Section>
      <div className="line">
        <h3>操作時間軸</h3>
        {!parallel && !a.expanded && (
          <button
            onClick={() => {
              if (!a.route) a.go("detail", { p, ctx });
              a.expand(true);
              requestAnimationFrame(() => area.current?.scrollIntoView());
            }}
          >
            ⤢ 展開
          </button>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={deleted}
            onChange={(e) => show(e.target.checked)}
          />
          顯示已裁剪 ({p.deleted.length})
        </label>
      </div>
      <div ref={area} className={parallel ? "waves parallel" : "waves"}>
        {!parallel && (
          <div className="segments">
            {waves.map((w) => (
              <button
                key={w}
                onClick={() =>
                  document
                    .getElementById("wave-" + w)
                    ?.scrollIntoView({ block: "start" })
                }
              >
                W{w}
              </button>
            ))}
          </div>
        )}
        {waves.map((w) => {
          const steps = r.steps.filter((s) => s.wave === w);
          return (
            <section
              className={"timeline " + (highlight === w ? "highlight" : "")}
              id={"wave-" + w}
              key={w}
            >
              <h3>
                W{w}{" "}
                <small>
                  動作{" "}
                  {sec(steps.reduce((n, s) => n + s.milliseconds, 0) / 1000)} 秒
                </small>
              </h3>
              {p.script.turns.map((t, i) => {
                if (t.wave !== w) return null;
                const actions = steps
                  .filter((s) => s.turn === i + 1)
                  .map((step) => ({ step }));
                const cuts = p.deleted.filter((d) => d.turn === i + 1);
                if (deleted)
                  for (const cut of [...cuts].reverse())
                    actions.splice(cut.index, 0, { cut });
                return (
                  <React.Fragment key={i}>
                    {actions.map(({ step, cut }, j) => {
                      const x = step?.action || cut.action;
                      const caster =
                        x.kind === "skill"
                          ? r.party.find((f) => f?.original_slot === x.seat)
                          : null;
                      return (
                        <button
                          key={j}
                          className={
                            "action " +
                            (cut ? "cut" : x.kind === "np" ? "np" : "")
                          }
                          onClick={() =>
                            cut
                              ? a.sheet("省鍵原因", <p>{cut.reason}</p>)
                              : exportSheet(w)
                          }
                        >
                          <span>
                            {cut ? "✂ " : ""}
                            {cut ? <s>{actionName(x)}</s> : actionName(x)}
                            {caster?.skill_levels?.[x.skill - 1] === 10 && (
                              <b className="lv">Lv.10</b>
                            )}
                            {step?.skipped && " · 跳過"}
                          </span>
                          <small>
                            {step
                              ? sec(step.milliseconds / 1000) + " 秒"
                              : "已裁剪"}
                          </small>
                        </button>
                      );
                    })}
                    {!deleted && cuts.length > 0 && (
                      <button onClick={() => show(true)}>
                        ✂ 已裁剪 {cuts.length} 個動作
                      </button>
                    )}
                  </React.Fragment>
                );
              })}
              <p className={r.zero_random ? "success" : "caption"}>
                {r.zero_random
                  ? "✓ 最低 0.9 倍仍擊殺"
                  : r.evidence.face_cards
                    ? "△ 補刀結果依假設而定"
                    : "◇ 依列出的練度與條件通關"}
              </p>
            </section>
          );
        })}
      </div>
      {pinned && (
        <aside className="exportColumn" tabIndex={-1}>
          <h3>匯出 FGA</h3>
          <ExportPanel
            p={p}
            ctx={ctx}
            wave={highlight}
            jump={(w) => {
              light(w);
              document.getElementById("wave-" + w)?.scrollIntoView();
            }}
          />
        </aside>
      )}
      <Footer>
        <button
          onClick={async () => {
            try {
              await command(ctx, p);
              setCopied(true);
              setTimeout(() => setCopied(false), 2000);
            } catch {
              a.toast("無法複製指令");
            }
          }}
        >
          {copied ? "已複製 ✓" : "複製指令"}
        </button>
        <button className="primary" onClick={() => exportSheet(null)}>
          {pinned ? "前往匯出欄" : "匯出 FGA ›"}
        </button>
      </Footer>
    </>
  );
}
function ExportPanel({ p, ctx, wave, jump }) {
  const a = usePhone(),
    [data, set] = useState(null),
    [err, fail] = useState(""),
    [busy, working] = useState(""),
    [copied, copy] = useState(false),
    [saved, done] = useState(false);
  useEffect(() => {
    let active = true;
    call("export_fga", {
      request: {
        plan: planInput(ctx, p),
        settings: {
          name: "FGO " + ctx.quest + " · " + sec(p.replay.seconds) + "s",
        },
      },
    })
      .then((x) => {
        if (active) set(x);
      })
      .catch(() => {
        if (active) fail("這組指令無法匯出，請檢查重播結果。");
      });
    return () => {
      active = false;
    };
  }, [p, ctx]);
  async function perform(action) {
    if (busy || !data) return;
    working(action);
    fail("");
    try {
      if (action === "copy") {
        await copyText(data.autoskill_cmd);
        copy(true);
        setTimeout(() => copy(false), 2000);
      }
      if (
        action === "save" &&
        (await saveFga(
          data.file,
          "fgo-" + ctx.quest + "-" + sec(p.replay.seconds) + "s.fga",
        ))
      ) {
        done(true);
        a.pref({
          exports: [
            [ctx.quest, Date.now()],
            ...(a.regPrefs.exports || []),
          ].slice(0, 25),
        });
      }
      if (action === "share") await call("share_fga", { file: data.file });
    } catch {
      fail("操作未完成，請重新選擇目的地或再試一次。");
    } finally {
      working("");
    }
  }
  return (
    <>
      <ErrorCard>{err}</ErrorCard>
      {!data ? (
        <p role="status">正在驗證重播與 FGA 設定…</p>
      ) : (
        <>
          {p.replay.evidence.face_cards > 0 && (
            <p className="warning">此方案需要補刀，掛機結果依普通卡而定。</p>
          )}
          <h3>技能指令</h3>
          <div className="command">
            {data.autoskill_cmd.split(",#,").map((s, i) => (
              <button
                className={wave === i + 1 ? "selected" : ""}
                key={i}
                onClick={() => jump(i + 1)}
                aria-label={"查看 W" + (i + 1)}
              >
                {i > 0 ? ",#," : ""}
                {s || "—"}
              </button>
            ))}
          </div>
          <button disabled={!!busy} onClick={() => perform("copy")}>
            {copied ? "已複製 ✓" : "複製 autoskill_cmd"}
          </button>
          <p className="caption">
            {ctx.rules.support_mlb ? "助戰須滿破 · " : ""}令咒{" "}
            {p.replay.spells_used} 畫 ·{" "}
            {p.replay.evidence.assumptions.length ? "含假設練度" : "無練度假設"}
          </p>
          <button
            className="primary"
            disabled={!!busy}
            onClick={() => perform("save")}
          >
            {busy === "save" ? "儲存中…" : "儲存 .fga 檔案"}
          </button>
          {saved && <p className="success">✓ .fga 已寫入所選位置</p>}
          <p>
            開啟 FGA → Battle Configs / Library → Import → 選擇剛儲存的 .fga
            檔。 Preview 請選 Import (Legacy JSON)。
          </p>
          {android && (
            <button disabled={!!busy} onClick={() => perform("share")}>
              傳到其他裝置
            </button>
          )}
        </>
      )}
    </>
  );
}
function balance(b) {
  return b.owned == null
    ? "庫存未知 · 需要 " + b.needed
    : "持有 " +
        b.owned +
        " / 需要 " +
        b.needed +
        (b.missing ? " · ✗ 缺 " + b.missing : " · ✓ 足夠");
}
function upgrade(u) {
  return typeof u.kind === "string"
    ? { Ascension: "靈基", Grail: "聖杯", Level: "等級" }[u.kind]
    : u.kind.Active != null
      ? "技能 " + u.kind.Active
      : "附加技能 " + u.kind.Append;
}
export function NearDetail({ candidate, ctx }) {
  const a = usePhone(),
    [report, load] = useState(null),
    [err, fail] = useState(""),
    [choice, select] = useState(0),
    [checks, check] = useState({});
  useEffect(() => {
    let live = true;
    call("advise_upgrades", {
      request: {
        context: ctx,
        candidate,
        options: { max_dimensions: 2, max_probes: 600, top: 6 },
      },
    })
      .then((r) => {
        if (live) load(r);
      })
      .catch(() => {
        if (live) fail("養成試算失敗，請重新選擇候選。");
      });
    return () => {
      live = false;
    };
  }, [candidate, ctx]);
  const options =
      report?.options.filter(
        (o) =>
          !a.noScarce ||
          !(
            o.cost.lores ||
            o.cost.grails ||
            o.upgrades.some((u) => u.to === 10 && typeof u.kind === "object")
          ),
      ) || [],
    opt = options[choice] || options[0];
  const scarce =
    opt &&
    (opt.cost.lores ||
      opt.cost.grails ||
      opt.upgrades.some((u) => u.to === 10 && typeof u.kind === "object"));
  const mats = opt
    ? [
        ["QP", opt.inventory.qp],
        ...Object.entries(opt.inventory.materials).map(([id, b]) => [
          a.choices?.items?.[id]?.name || "#" + id,
          b,
          +id,
        ]),
        ...Object.entries(opt.inventory.servant_coins).map(([id, b]) => [
          "從者硬幣 #" + id,
          b,
        ]),
        ["五星猛火", opt.inventory.all_class_five_star_embers],
      ].filter(([, b]) => b.needed > 0)
    : [];
  return (
    <>
      {!!scarce && (
        <aside className="scarce" aria-live="polite">
          <strong>⛔ 需要稀缺資源</strong>
          {opt.cost.lores > 0 && (
            <div>傳承結晶 · {balance(opt.inventory.lores)}</div>
          )}
          {opt.cost.grails > 0 && (
            <div>聖杯 · {balance(opt.inventory.grails)}</div>
          )}
          {opt.upgrades.some(
            (u) => u.to === 10 && typeof u.kind === "object",
          ) && <b className="lv">Lv.10</b>}
          <button
            onClick={() => {
              a.setNoScarce(true);
              a.root();
              a.toast("已排除稀缺資源方案", () => a.setNoScarce(false));
            }}
          >
            排除需要稀缺資源的方案
          </button>
        </aside>
      )}
      <div className="pageTitle">
        <h2>差一點點</h2>
        <p>{deficit(candidate.deficit)}</p>
      </div>
      <Team party={candidate.party} />
      <ErrorCard>{err}</ErrorCard>
      {!report && !err && <p role="status">正在重播候選與比對庫存…</p>}
      {report && !opt && (
        <Empty title="沒有符合的養成方案">
          {report.truncated
            ? "已達養成試算預算。"
            : "現有養成資料未能驗證可通關的調整。"}
        </Empty>
      )}
      {opt && (
        <>
          <label>
            可行方案
            <select value={choice} onChange={(e) => select(+e.target.value)}>
              {options.map((o, i) => (
                <option key={i} value={i}>
                  方案 {i + 1} · {sec(o.replay.seconds)} 秒
                </option>
              ))}
            </select>
          </label>
          <Section title="養成需求" summary={opt.upgrades.length + " 項"} open>
            {opt.upgrades.map((u, i) => (
              <p key={i}>
                {a.choices?.servants.find(
                  (s) => s.id === a.player?.servants[u.copy]?.card.id,
                )?.name || u.copy}{" "}
                · {upgrade(u)} {u.from} → {u.to}
                {u.to === 10 && typeof u.kind === "object" && (
                  <b className="lv">Lv.10</b>
                )}
              </p>
            ))}
          </Section>
          <Section
            title="素材與庫存"
            summary={
              opt.inventory.availability === "available" ? "✓ 足夠" : "檢視需求"
            }
            open
          >
            {mats.map(([name, b, id]) => (
              <div className="material" key={name}>
                <strong>{name}</strong>
                <span>{balance(b)}</span>
                {b.owned == null && (
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={!!checks[name]}
                      onChange={() =>
                        check({ ...checks, [name]: !checks[name] })
                      }
                    />
                    標記已持有
                  </label>
                )}
                {id && b.missing > 0 && (
                  <button
                    onClick={() => {
                      if (opt.farms[id]?.length) {
                        const f = opt.farms[id][0];
                        a.choose({ id: f.quest, name: f.name }, f.phase);
                      } else a.sheet("素材反查", <Materials initial={id} />);
                    }}
                  >
                    去刷 →
                  </button>
                )}
              </div>
            ))}
            <button
              onClick={() =>
                copyText(mats.map(([n, b]) => n + " " + balance(b)).join("\n"))
                  .then(() => a.toast("已複製 ✓"))
                  .catch(() => a.toast("複製失敗"))
              }
            >
              複製需求清單
            </button>
          </Section>
        </>
      )}
      {report?.truncated && (
        <p className="caption">已達試算預算 · {report.probes} 次重播</p>
      )}
    </>
  );
}
