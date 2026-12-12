import React, { useEffect, useState } from "react";
import {
  Empty,
  ErrorCard,
  Footer,
  NumberField,
  Section,
  SyncCard,
  usePhone,
} from "./ui.jsx";
import { classes, regionOptions, regions, weekdays } from "./box-data.js";
import { call } from "./platform.js";

export function QuestPage() {
  const a = usePhone(),
    { rules: r, phaseData: p, selected: s } = a,
    set = a.patchRules;
  const [custom, showCustom] = useState(false);
  const units = a.choices?.servants || [],
    ces = a.choices?.equips || [];
  return (
    <>
      <div className="pageTitle">
        <h2>關卡與條件</h2>
        <p>選擇周回目標，調整陣容限制。</p>
      </div>
      <button className="choice featured" onClick={() => a.go("picker")}>
        <span className="choiceIcon">⚑</span>
        <span>
          <strong>{s?.name || "選擇關卡"}</strong>
          <small>
            {s
              ? "Phase " +
                s.phase +
                (p ? " · " + p.quest.consume + " AP" : "") +
                (p?.enemy_source_region && p.enemy_source_region !== p.region
                  ? ` · 敵方援引 ${p.enemy_source_region}`
                  : "")
              : "活動、日常與 Free Quest"}
          </small>
        </span>
        <b>›</b>
      </button>
      {p && !a.dual && <QuestDetail />}
      <Section title="加成與後排" summary={(r.event_slots || 0) + " 加成"} open>
        <div className="segments">
          {[
            [0, "不限"],
            [6, "6"],
            [5, "5"],
            [-1, "自訂"],
          ].map(([n, label]) => (
            <button
              key={n}
              aria-pressed={
                n === -1 ? custom : !custom && n === (r.event_slots || 0)
              }
              onClick={() => {
                showCustom(n === -1);
                if (n >= 0) set({ event_slots: n });
              }}
            >
              {label}
            </button>
          ))}
        </div>
        {(custom || ![0, 5, 6].includes(r.event_slots || 0)) && (
          <NumberField
            label="活動禮裝下限"
            value={r.event_slots || 0}
            max={6}
            onChange={(n) => set({ event_slots: n })}
          />
        )}
        <NumberField
          label="絆加成下限（%）"
          value={(r.bond_per_mille || 0) / 10}
          max={100}
          onChange={(n) => set({ bond_per_mille: n * 10 })}
        />
        <NumberField
          label="QP 加成下限（%）"
          value={(r.qp_per_mille || 0) / 10}
          max={100}
          onChange={(n) => set({ qp_per_mille: n * 10 })}
        />
        {[1, 2, 3].map((i) =>
          a.dual ? (
            <button
              className="serverRow"
              key={i}
              onClick={() => a.go("rule", { slot: i })}
            >
              後排 {i} · {r.rear?.[i] || "不鎖定"} ›
            </button>
          ) : (
            <label key={i}>
              後排 {i}
              <select
                value={r.rear?.[i] || ""}
                onChange={(e) => {
                  const next = { ...r.rear };
                  if (e.target.value) next[i] = e.target.value;
                  else delete next[i];
                  set({ rear: next });
                }}
              >
                <option value="">不鎖定</option>
                {Object.entries(a.player?.servants || {}).map(([k, v]) => (
                  <option key={k} value={k}>
                    {units.find((s) => s.id === v.card.id)?.name || v.card.id} ·{" "}
                    {k}
                  </option>
                ))}
              </select>
            </label>
          ),
        )}
      </Section>
      <Section
        title="御主 Cost"
        summary={r.max_cost == null ? "不限" : String(r.max_cost)}
      >
        <label className="check">
          <input
            type="checkbox"
            checked={r.max_cost != null}
            onChange={(e) => set({ max_cost: e.target.checked ? 115 : null })}
          />
          限制 Cost
        </label>
        {r.max_cost != null && (
          <NumberField
            label="Cost 上限"
            value={r.max_cost}
            max={200}
            onChange={(n) => set({ max_cost: n })}
          />
        )}
      </Section>
      <Section
        title="助戰條件"
        summary={r.support_servant ? "指定從者" : "自動"}
      >
        {a.dual ? (
          <>
            <button
              className="serverRow"
              onClick={() => a.go("rule", { field: "support_servant" })}
            >
              助戰從者 ·{" "}
              {units.find((u) => u.id === r.support_servant)?.name || "自動"} ›
            </button>
            <button
              className="serverRow"
              onClick={() => a.go("rule", { field: "support_ce" })}
            >
              助戰禮裝 ·{" "}
              {ces.find((u) => u.id === r.support_ce)?.name || "不限"} ›
            </button>
          </>
        ) : (
          <>
            <label>
              助戰從者
              <select
                value={r.support_servant || ""}
                onChange={(e) =>
                  set({ support_servant: Number(e.target.value) || null })
                }
              >
                <option value="">自動選擇</option>
                {units
                  .filter((x) => x.np)
                  .map((u) => (
                    <option key={u.id} value={u.id}>
                      {u.name}
                    </option>
                  ))}
              </select>
            </label>
            <label>
              助戰禮裝
              <select
                value={r.support_ce || ""}
                onChange={(e) =>
                  set({ support_ce: Number(e.target.value) || null })
                }
              >
                <option value="">不限</option>
                {ces.map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={!!r.support_mlb}
            onChange={(e) => set({ support_mlb: e.target.checked })}
          />
          必須滿破
        </label>
        <p className="caption">
          助戰的練度依假設值試算。指定禮裝時，請在 FGA 選擇對應的助戰。
        </p>
      </Section>
      <Section
        title="亂數容錯"
        summary={r.mode === "FaceCards" ? "允許補刀" : "最低亂數"}
      >
        <button
          className="mode"
          aria-pressed={r.mode !== "FaceCards"}
          onClick={() => set({ mode: "Guaranteed", max_failure_percent: null })}
        >
          <strong>穩過模式</strong>
          <small>最低 0.9 倍亂數，排除補刀。</small>
        </button>
        <button
          className="mode"
          aria-pressed={r.mode === "FaceCards"}
          onClick={() => set({ mode: "FaceCards" })}
        >
          <strong>極速模式</strong>
          <small>可使用估計的普通卡傷害。</small>
        </button>
        {r.mode === "FaceCards" && (
          <>
            <NumberField
              label="每張補刀預估傷害"
              value={r.face_damage || 0}
              max={1000000}
              onChange={(n) => set({ face_damage: n })}
            />
            <label>
              可接受失敗率
              <select
                value={r.max_failure_percent ?? ""}
                onChange={(e) =>
                  set({
                    max_failure_percent: e.target.value
                      ? +e.target.value
                      : null,
                  })
                }
              >
                <option value="">不限 · 包含風險未知</option>
                {[5, 10, 20].map((n) => (
                  <option key={n} value={n}>
                    ≤ {n}%
                  </option>
                ))}
              </select>
            </label>
            <p className="caption">
              缺少機率資料的補刀方案無法通過百分比上限。
            </p>
          </>
        )}
      </Section>
      <Section title="其他條件" summary={(r.command_spells || 0) + " 畫令咒"}>
        <NumberField
          label="可用令咒"
          value={r.command_spells || 0}
          max={3}
          onChange={(n) => set({ command_spells: n })}
        />
        <label className="check">
          <input
            type="checkbox"
            checked={!!r.ban_swap}
            onChange={(e) => set({ ban_swap: e.target.checked })}
          />
          禁止換人
        </label>
        <label>
          御主禮裝
          <select
            value={a.mystic || ""}
            onChange={(e) => a.setMystic(Number(e.target.value) || null)}
          >
            <option value="">不指定</option>
            {a.choices?.mystic?.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name}
              </option>
            ))}
          </select>
        </label>
      </Section>
      {!a.catalog?.version && <SyncCard />}
      <Footer>
        {a.job ? (
          <button className="primary" onClick={a.cancel}>
            取消試算
          </button>
        ) : (
          <button
            className="primary"
            disabled={!s || a.loading}
            onClick={a.solve}
          >
            {!s
              ? "請先選擇關卡"
              : a.dirty
                ? "條件已變更 · 重新試算"
                : "開始試算"}
          </button>
        )}
      </Footer>
    </>
  );
}

export function RulePicker({ slot, field }) {
  const a = usePhone();
  const [filter, search] = useState("");
  const units = a.choices?.servants || [];
  const rows = slot
    ? Object.entries(a.player?.servants || {}).map(([id, s]) => ({
        id,
        name:
          (units.find((u) => u.id === s.card.id)?.name || s.card.id) +
          " · " +
          id,
      }))
    : field === "support_ce"
      ? a.choices?.equips || []
      : units.filter((u) => u.np);
  function select(id) {
    if (slot) {
      const rear = { ...a.rules.rear };
      if (id) rear[slot] = id;
      else delete rear[slot];
      a.patchRules({ rear });
    } else a.patchRules({ [field]: id });
    a.root();
  }
  return (
    <>
      <input
        className="search"
        type="search"
        enterKeyHint="search"
        placeholder="搜尋名稱或編號"
        value={filter}
        onChange={(e) => search(e.target.value)}
      />
      <button className="serverRow" onClick={() => select(null)}>
        解除指定
      </button>
      {rows
        .filter((x) =>
          (x.name + " " + x.id).toLowerCase().includes(filter.toLowerCase()),
        )
        .map((x) => (
          <button key={x.id} className="serverRow" onClick={() => select(x.id)}>
            {x.name}
          </button>
        ))}
    </>
  );
}
export function QuestDetail() {
  const a = usePhone(),
    p = a.phaseData;
  if (!p) return <button onClick={() => a.go("picker")}>更換關卡</button>;
  const fallbackRegion =
    p.enemy_source_region && p.enemy_source_region !== p.region
      ? p.enemy_source_region
      : null;
  const missingEnemyText =
    p.region === "JP"
      ? "資料不足（此關卡未提供敵方波次資料）"
      : "資料不足（此服及 JP 同關卡皆無敵方資料）";
  return (
    <section className="panel">
      <div className="line">
        <h3>{p.quest.name}</h3>
        {a.dual && <button onClick={() => a.go("picker")}>更換關卡</button>}
      </div>
      {fallbackRegion && (
        <p className="caption">敵方配置援引 {fallbackRegion} 同關卡資料</p>
      )}
      {p.stages?.length ? (
        p.stages.map((w) => (
          <p className="wave" key={w.wave}>
            <b>W{w.wave}</b>
            {w.enemies
              .map(
                (e) =>
                  (classes[e.svt?.className] || e.svt?.className) +
                  " " +
                  e.hp.toLocaleString(),
              )
              .join(" / ") || missingEnemyText}
          </p>
        ))
      ) : (
        <p className="caption">{missingEnemyText}</p>
      )}
    </section>
  );
}

export function Picker() {
  const a = usePhone(),
    [list, load] = useState(null),
    [q, query] = useState(""),
    [group, tab] = useState("event"),
    [error, fail] = useState(""),
    [limit, more] = useState(50),
    [showFav, fav] = useState(false),
    [attempt, retry] = useState(0);
  useEffect(() => {
    let alive = true;
    const expectedRegion = a.region;
    load(null);
    fail("");
    more(50);
    if (a.catalog?.version)
      call("list_quests", {
        region: expectedRegion,
        now: Math.floor(Date.now() / 1000),
      })
        .then((x) => {
          if (alive && (!x?.region || x.region === expectedRegion)) {
            load(x);
          }
        })
        .catch(() => {
          if (alive) fail("無法讀取關卡，請重試。");
        });
    return () => {
      alive = false;
    };
  }, [
    a.region,
    a.catalog?.version?.hash,
    a.catalog?.version?.timestamp,
    attempt,
  ]);
  const favorites = a.regPrefs.favorites || [];
  const rows =
    (group === "event"
      ? list?.event
      : group === "daily"
        ? list?.daily
        : list?.free) || [];
  const filtered = rows
    .filter(
      ({ quest }) =>
        (!showFav || favorites.includes(quest.id)) &&
        (!q ||
          (quest.name + " " + quest.id + " " + quest.recommendLv)
            .toLowerCase()
            .includes(q.toLowerCase())),
    )
    .sort(
      (x, y) =>
        (y.quest.recommendLv || "").includes("90++") -
        (x.quest.recommendLv || "").includes("90++"),
    );
  const regionName = regions[a.region] || a.region;
  const resetInfo =
    regionOptions.find((x) => x.code === a.region)?.reset || "";
  const dayLabel =
    list && Number.isInteger(list.weekday) ? weekdays[list.weekday] || "" : "";
  function choose(quest) {
    if (quest.phases.length <= 1) {
      a.choose(quest, quest.phases[0] || 1);
      return;
    }
    a.sheet(
      "選擇 Phase",
      <>
        {quest.phases.map((n) => (
          <button
            key={n}
            onClick={() => {
              a.closeSheet();
              a.choose(quest, n);
            }}
          >
            Phase {n}
          </button>
        ))}
      </>,
    );
  }
  return (
    <>
      <div className="pageTitle">
        <h2>選擇關卡</h2>
        <p>
          目前伺服器：{a.region} · {regionName}
        </p>
      </div>
      <input
        className="search"
        type="search"
        enterKeyHint="search"
        onFocus={() => {
          if (a.dual && !a.route) a.go("picker");
        }}
        placeholder="搜尋關卡名稱、ID 或 90++"
        value={q}
        onChange={(e) => {
          query(e.target.value);
          more(50);
        }}
      />
      <div className="segments">
        {[
          ["event", list ? `活動 (${list.event.length})` : "活動"],
          ["daily", list ? `日常 (${list.daily.length})` : "日常"],
          ["free", list ? `Free (${list.free.length})` : "Free"],
        ].map(([k, t]) => (
          <button
            key={k}
            aria-pressed={group === k}
            onClick={() => {
              tab(k);
              more(50);
            }}
          >
            {t}
          </button>
        ))}
      </div>
      {group === "daily" && list && (
        <p className="caption">
          {a.region} · {regionName}今日開放日常
          {dayLabel ? `（${dayLabel}` : ""}
          {dayLabel && resetInfo ? ` · ${resetInfo}）` : dayLabel ? "）" : ""}
        </p>
      )}
      <div className="line">
        <button aria-pressed={showFav} onClick={() => fav(!showFav)}>
          ☆ 收藏
        </button>
        <button onClick={() => a.sheet("素材反查", <Materials />)}>
          素材反查
        </button>
      </div>
      <ErrorCard>
        {error && (
          <>
            {error}{" "}
            <button
              onClick={() => {
                fail("");
                retry(attempt + 1);
              }}
            >
              重試
            </button>
          </>
        )}
      </ErrorCard>
      {!a.catalog?.version ? (
        <SyncCard />
      ) : !list && !error ? (
        <p role="status">讀取 {a.region} 關卡…</p>
      ) : !rows.length ? (
        group === "event" ? (
          <>
            <Empty title={`${a.region} 目前沒有進行中的活動關卡`}>
              {regionName}目前無開放中的期間限定活動，可切換至「日常」或「Free」分頁。
            </Empty>
            <button type="button" onClick={() => tab("daily")}>
              查看今日日常
            </button>
          </>
        ) : group === "daily" ? (
          <Empty title={`${a.region} 今日沒有開放中的日常關卡`}>
            請確認該服圖鑑是否已同步至最新版本。
          </Empty>
        ) : (
          <Empty title={`${a.region} 目前沒有 Free Quest`}>
            請確認該服圖鑑是否已同步。
          </Empty>
        )
      ) : !filtered.length ? (
        <Empty title="沒有符合的關卡">調整搜尋、收藏或活動分類。</Empty>
      ) : (
        filtered.slice(0, limit).map(({ quest, availability }) => (
          <div key={quest.id} className="questRow">
            <button onClick={() => choose(quest)}>
              <strong>{quest.name}</strong>
              <small>
                {quest.consume} AP ·{" "}
                {quest.recommendLv ? "Lv." + quest.recommendLv + " · " : ""}
                {availability === "Conditional" ? "條件開放" : "開放中"} · #
                {quest.id}
              </small>
            </button>
            <button
              aria-label={"收藏 " + quest.name}
              aria-pressed={favorites.includes(quest.id)}
              onClick={() =>
                a.pref({
                  favorites: favorites.includes(quest.id)
                    ? favorites.filter((x) => x !== quest.id)
                    : [...favorites, quest.id],
                })
              }
            >
              {favorites.includes(quest.id) ? "★" : "☆"}
            </button>
          </div>
        ))
      )}
      {filtered.length > limit && (
        <button onClick={() => more(limit + 50)}>顯示更多關卡</button>
      )}
      <details>
        <summary>使用已知關卡 ID</summary>
        <DirectQuest />
      </details>
    </>
  );
}
function DirectQuest() {
  const a = usePhone(),
    [id, setId] = useState(""),
    [phase, setPhase] = useState(1);
  return (
    <div className="sectionBody">
      <label>
        關卡 ID
        <input
          type="number"
          inputMode="numeric"
          value={id}
          onChange={(e) => setId(e.target.value)}
        />
      </label>
      <NumberField
        label="Phase"
        value={phase}
        min={1}
        max={99}
        onChange={setPhase}
      />
      <button
        disabled={!Number(id)}
        onClick={() => a.choose({ id: Number(id) }, phase)}
      >
        載入關卡
      </button>
    </div>
  );
}
export function Materials({ initial }) {
  const a = usePhone(),
    [id, set] = useState(initial || ""),
    [ans, result] = useState(null),
    [busy, work] = useState(false),
    [err, fail] = useState("");
  async function lookup() {
    work(true);
    fail("");
    try {
      result(
        await call("material_lookup", {
          region: a.region,
          item: +id,
          candidates: a.choices?.phases || [],
        }),
      );
    } catch {
      fail("素材查詢失敗，請重新整理圖鑑。");
    } finally {
      work(false);
    }
  }
  return (
    <>
      <label>
        素材
        <select
          value={id}
          onChange={(e) => {
            set(e.target.value);
            result(null);
          }}
        >
          <option value="">選擇素材</option>
          {Object.values(a.choices?.items || {}).map((i) => (
            <option key={i.id} value={i.id}>
              {i.name}
            </option>
          ))}
        </select>
      </label>
      <button disabled={!id || busy} onClick={lookup}>
        {busy ? "查詢中…" : "比較已載入關卡的每 AP 掉率"}
      </button>
      <ErrorCard>{err}</ErrorCard>
      {ans && !ans.matches.length && <p>已載入的關卡沒有此素材的掉落樣本。</p>}
      {ans?.matches.map((m) => (
        <button
          key={m.quest + "-" + m.phase}
          onClick={() => {
            a.closeSheet();
            a.choose({ id: m.quest }, m.phase);
          }}
        >
          #{m.quest} · Phase {m.phase} ·{" "}
          {m.per_ap?.denominator
            ? (
                Number(m.per_ap.numerator) / Number(m.per_ap.denominator)
              ).toFixed(3) + " / AP"
            : "免 AP"}
        </button>
      ))}
    </>
  );
}
