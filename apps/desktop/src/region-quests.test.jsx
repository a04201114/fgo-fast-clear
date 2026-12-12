// @vitest-environment jsdom
import React, { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const tauriState = vi.hoisted(() => ({ enabled: true }));
vi.mock("@tauri-apps/api/core", () => ({
  isTauri: () => tauriState.enabled,
  invoke: vi.fn(),
}));
vi.mock("./platform.js", () => ({
  android: true,
  call: vi.fn(),
  prepare: vi.fn(),
  pickBytes: vi.fn(),
  pasteBytes: vi.fn(),
  backListener: vi.fn().mockResolvedValue(() => {}),
  tap: vi.fn(),
  saveBox: vi.fn(),
  saveFga: vi.fn(),
  copyText: vi.fn(),
}));

import { App } from "./main.jsx";
import { Picker, QuestDetail } from "./Quests.jsx";
import { Phone } from "./ui.jsx";
import { call } from "./platform.js";

let host, root;

const clickButton = async (label) =>
  act(async () => {
    const btn = [...host.querySelectorAll("button")].find((el) =>
      el.textContent.includes(label),
    );
    expect(btn, `missing button containing "${label}"`).toBeTruthy();
    btn.click();
  });

const flush = async () =>
  act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });

const setViewport = (width, height) => {
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    value: width,
  });
  Object.defineProperty(window, "innerHeight", {
    configurable: true,
    value: height,
  });
};

beforeEach(() => {
  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  tauriState.enabled = true;
  localStorage.clear();
  setViewport(390, 844);
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  call.mockReset();
});

afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

describe("first-launch server selection gate", () => {
  it("asks for server before entering main app, persists choice, and skips prompt on relaunch", async () => {
    let storedPrefs = { active: null, region_confirmed: false, regions: {} };
    const catalogCalls = [];
    call.mockImplementation(async (op, args) => {
      if (op === "get_preferences") return storedPrefs;
      if (op === "set_preferences") {
        storedPrefs = args.settings;
        return null;
      }
      if (op === "box_status") return null;
      if (op === "current_search") return null;
      if (op === "catalog_status") {
        catalogCalls.push(args.region);
        return {
          region: args.region,
          planning_ready: true,
          version: { hash: "v1-" + args.region, timestamp: 100 },
          servants: 1,
          equips: 0,
          wars: 1,
        };
      }
      if (op === "player_snapshot") return null;
      if (op === "picker_catalog") {
        return { servants: [], equips: [], items: {}, phases: [], mystic: [] };
      }
      if (op === "list_quests") {
        return {
          region: args.region,
          now: args.now,
          weekday: 5,
          reset_offset_seconds: 8 * 3600,
          event: [],
          daily: [],
          free: [],
        };
      }
      return null;
    });

    await act(async () => {
      root.render(<App />);
    });
    await flush();

    // First launch shows all 5 servers and blocks main screen
    expect(host.querySelector('[data-onboarding="true"]')).toBeTruthy();
    expect(host.querySelector("nav")).toBeNull();
    expect(catalogCalls).toEqual([]);
    for (const label of [
      "JP · 日服",
      "NA · 美服",
      "TW · 台服",
      "CN · 簡中服",
      "KR · 韓服",
    ]) {
      expect(host.textContent).toContain(label);
    }

    const confirmBtn = host.querySelector(".regionGateFooter button.primary");
    expect(confirmBtn.disabled).toBe(true);

    // Choose TW and confirm
    await clickButton("TW · 台服");
    expect(confirmBtn.disabled).toBe(false);
    await clickButton("確認進入");
    await flush();

    expect(host.querySelector('[data-onboarding="true"]')).toBeNull();
    expect(storedPrefs.active).toBe("TW");
    expect(storedPrefs.region_confirmed).toBe(true);
    expect(catalogCalls).toEqual(["TW"]);
    expect(host.querySelector("button.region")?.textContent).toContain("TW");

    // Relaunch app with persisted preferences: should NOT show onboarding again
    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => {
      root.render(<App />);
    });
    await flush();

    expect(host.querySelector('[data-onboarding="true"]')).toBeNull();
    expect(host.querySelector("button.region")?.textContent).toContain("TW");
  });

  it("supports all 6 responsive window modes including compact height < 480dp without rail offset", async () => {
    tauriState.enabled = false;
    for (const [w, h, expectedMode, expectedCompact] of [
      [360, 640, "P", false],
      [360, 400, "PS", true],
      [560, 360, "LC", true],
      [844, 390, "LD", true],
      [700, 530, "M", false],
      [1280, 800, "T", false],
    ]) {
      setViewport(w, h);
      await act(async () => root.unmount());
      root = createRoot(host);
      await act(async () => {
        root.render(<App />);
      });
      await flush();

      const phone = host.querySelector(".phone");
      expect(phone.dataset.mode).toBe(expectedMode);
      expect(phone.dataset.onboarding).toBe("true");
      expect(phone.classList.contains("compactWindow")).toBe(expectedCompact);
      expect(phone.style.getPropertyValue("--rail")).toBe("0px");
      expect(host.querySelector(".regionGateBody")).toBeTruthy();
      expect(host.querySelector(".regionGateFooter button.primary")).toBeTruthy();
    }

    // Confirming in browser mode persists to localStorage and skips prompt on reload
    await clickButton("NA · 美服");
    await clickButton("確認進入");
    await flush();
    expect(host.querySelector('[data-onboarding="true"]')).toBeNull();
    expect(host.querySelector("button.region")?.textContent).toContain("NA");

    await act(async () => root.unmount());
    root = createRoot(host);
    await act(async () => {
      root.render(<App />);
    });
    await flush();
    expect(host.querySelector('[data-onboarding="true"]')).toBeNull();
    expect(host.querySelector("button.region")?.textContent).toContain("NA");
  });
});

describe("regional quest picker isolation and filtering", () => {
  const mkQuest = (id, name, recommendLv = "90") => ({
    quest: {
      id,
      name,
      consume: 40,
      recommendLv,
      phases: [1],
    },
    availability: "Open",
  });

  const renderPicker = async (region, hash = "h1") =>
    act(async () => {
      root.render(
        <Phone.Provider
          value={{
            region,
            catalog: { version: { hash, timestamp: 1 } },
            regPrefs: { favorites: [] },
            dual: false,
            route: { name: "picker" },
            go: vi.fn(),
            choose: vi.fn(),
            sheet: vi.fn(),
            closeSheet: vi.fn(),
            pref: vi.fn(),
            choices: { items: {}, phases: [] },
          }}
        >
          <Picker />
        </Phone.Provider>,
      );
    });

  it("shows only current server ongoing events, empty state when none, and today daily quests on region switch", async () => {
    const responses = {
      TW: {
        region: "TW",
        now: 1797028481,
        weekday: 5,
        reset_offset_seconds: 8 * 3600,
        event: [mkQuest(94141601, "TW 活動周回本", "90++")],
        daily: [mkQuest(94006821, "TW 週五術修練場")],
        free: [mkQuest(93031301, "TW Free Quest")],
      },
      JP: {
        region: "JP",
        now: 1797028481,
        weekday: 6,
        reset_offset_seconds: 9 * 3600,
        event: [],
        daily: [mkQuest(94006801, "JP 週六劍修練場")],
        free: [mkQuest(93000001, "JP Free Quest")],
      },
    };
    call.mockImplementation(async (op, args) => {
      expect(op).toBe("list_quests");
      return responses[args.region];
    });

    await renderPicker("TW", "tw-v1");
    await flush();

    // Event tab shows ONLY TW event quest, not daily/free/JP quests
    expect(host.textContent).toContain("TW 活動周回本");
    expect(host.textContent).not.toContain("TW 週五術修練場");
    expect(host.textContent).not.toContain("JP 週六劍修練場");

    // Daily tab shows ONLY TW today daily quest and server clock info
    await clickButton("日常 (1)");
    expect(host.textContent).toContain("TW 週五術修練場");
    expect(host.textContent).toContain("週五");
    expect(host.textContent).toContain("UTC+8");
    expect(host.textContent).not.toContain("TW Free Quest");

    // Switch back to event tab, then switch server to JP (no ongoing event)
    await clickButton("活動 (1)");
    await renderPicker("JP", "jp-v1");
    await flush();

    // Must NOT leak TW quest; must show clear empty state for JP events
    expect(host.textContent).not.toContain("TW 活動周回本");
    expect(host.textContent).toContain("JP 目前沒有進行中的活動關卡");

    // Quick button jumps to JP today daily quests
    await clickButton("查看今日日常");
    expect(host.textContent).toContain("JP 週六劍修練場");
    expect(host.textContent).toContain("週六");
    expect(host.textContent).toContain("UTC+9");
    expect(host.textContent).not.toContain("TW 週五術修練場");
  });

  it("ignores stale responses from a previous region after switching servers", async () => {
    let resolveTw;
    call.mockImplementation(async (op, args) => {
      if (args.region === "TW") {
        return new Promise((done) => {
          resolveTw = done;
        });
      }
      return {
        region: "NA",
        now: args.now,
        weekday: 5,
        reset_offset_seconds: 0,
        event: [mkQuest(94138601, "NA Christmas Node")],
        daily: [],
        free: [],
      };
    });

    await renderPicker("TW", "tw-v1");
    await renderPicker("NA", "na-v1");
    await flush();

    expect(host.textContent).toContain("NA Christmas Node");

    // Late TW response arrives after switching to NA and must be discarded
    await act(async () => {
      resolveTw({
        region: "TW",
        now: 1,
        weekday: 5,
        reset_offset_seconds: 8 * 3600,
        event: [mkQuest(94141601, "Stale TW Quest")],
        daily: [],
        free: [],
      });
    });
    await flush();

    expect(host.textContent).toContain("NA Christmas Node");
    expect(host.textContent).not.toContain("Stale TW Quest");
  });

  it("switches region from the server switcher sheet and reloads quests for the new region", async () => {
    let storedPrefs = { active: "JP", region_confirmed: true, regions: {} };
    const listedRegions = [];
    call.mockImplementation(async (op, args) => {
      if (op === "get_preferences") return storedPrefs;
      if (op === "set_preferences") {
        storedPrefs = args.settings;
        return null;
      }
      if (op === "box_status" || op === "current_search") return null;
      if (op === "catalog_status") {
        return {
          region: args.region,
          planning_ready: true,
          version: { hash: "v-" + args.region, timestamp: 10 },
          servants: 1,
          equips: 0,
          wars: 1,
        };
      }
      if (op === "player_snapshot") return null;
      if (op === "picker_catalog") {
        return { servants: [], equips: [], items: {}, phases: [], mystic: [] };
      }
      if (op === "list_quests") {
        listedRegions.push(args.region);
        return {
          region: args.region,
          now: args.now,
          weekday: args.region === "KR" ? 6 : 5,
          reset_offset_seconds: args.region === "KR" ? 9 * 3600 : 8 * 3600,
          event:
            args.region === "KR"
              ? [mkQuest(95001, "KR Event Node")]
              : [mkQuest(94001, "JP Event Node")],
          daily: [],
          free: [],
        };
      }
      return null;
    });

    await act(async () => {
      root.render(<App />);
    });
    await flush();

    // Navigate to Quest tab -> Picker
    await clickButton("關卡");
    await flush();
    await clickButton("選擇關卡");
    await flush();
    expect(host.textContent).toContain("JP Event Node");

    // Back to root and switch server via region switcher sheet to KR
    await clickButton("‹");
    await flush();
    await clickButton("JP ⌄");
    await flush();
    await clickButton("KR · 韓服");
    await flush();

    expect(storedPrefs.active).toBe("KR");
    expect(host.querySelector("button.region")?.textContent).toContain("KR");

    // Open Picker again: must show KR quest, never JP quest
    await clickButton("選擇關卡");
    await flush();
    expect(host.textContent).toContain("KR Event Node");
    expect(host.textContent).not.toContain("JP Event Node");
    expect(listedRegions).toEqual(["JP", "KR"]);
  });
});

describe("cross-region enemy fallback display and solve flow", () => {
  it("shows JP enemy fallback indicator while keeping TW quest title and allowing solve", async () => {
    const searchCalls = [];
    const twFallbackPhase = {
      region: "TW",
      version: { hash: "tw-v1", timestamp: 10 },
      quest: {
        id: 93000001,
        name: "宅邸殘跡",
        consume: 3,
        recommendLv: "5",
        phases: [1, 2, 3],
      },
      phase: 3,
      enemy_hash: "1_0301_2a84655",
      enemy_source_region: "JP",
      stages: [
        {
          wave: 1,
          enemies: [
            {
              uniqueId: 7,
              name: "スケルトン",
              hp: 808,
              svt: { id: 9930100, className: "saber", attribute: "human" },
            },
          ],
        },
        {
          wave: 2,
          enemies: [
            {
              uniqueId: 8,
              name: "スケルトンＡ",
              hp: 808,
              svt: { id: 9930100, className: "saber", attribute: "human" },
            },
            {
              uniqueId: 9,
              name: "スケルトンＢ",
              hp: 1007,
              svt: { id: 9930100, className: "saber", attribute: "human" },
            },
          ],
        },
      ],
      drops: [],
    };
    let storedPrefs = { active: "TW", region_confirmed: true, regions: {} };
    call.mockImplementation(async (op, args) => {
      if (op === "get_preferences") return storedPrefs;
      if (op === "set_preferences") {
        storedPrefs = args.settings;
        return null;
      }
      if (op === "box_status" || op === "current_search") return null;
      if (op === "catalog_status") {
        return {
          region: args.region,
          planning_ready: true,
          version: { hash: "tw-v1", timestamp: 10 },
          servants: 1,
          equips: 0,
          wars: 1,
        };
      }
      if (op === "player_snapshot") {
        return {
          region: "TW",
          profile: "phone",
          origin: "Manual",
          servants: {},
          equips: {},
          items: {},
          mystic_codes: {},
        };
      }
      if (op === "picker_catalog") {
        return {
          servants: [
            { id: 101, collectionNo: 7, name: "Saber", np: 1001, className: "saber" },
          ],
          equips: [],
          items: {},
          phases: [],
          mystic: [],
        };
      }
      if (op === "list_quests") {
        return {
          region: "TW",
          now: args.now,
          weekday: 5,
          reset_offset_seconds: 8 * 3600,
          event: [],
          daily: [],
          free: [
            {
              quest: {
                id: 93000001,
                name: "宅邸殘跡",
                consume: 3,
                recommendLv: "5",
                phases: [3],
              },
              availability: "Open",
            },
          ],
        };
      }
      if (op === "quest_phase") {
        expect(args).toEqual({ region: "TW", quest: 93000001, phase: 3 });
        return twFallbackPhase;
      }
      if (op === "search_plans") {
        searchCalls.push(args.request);
        return {
          plans: [],
          near: [],
          notes: [],
          stats: {
            parties: 1,
            replayed: 1,
            budget_reached: false,
            diagnostics: [],
          },
        };
      }
      return null;
    });

    await act(async () => {
      root.render(<App />);
    });
    await flush();

    await clickButton("關卡");
    await flush();
    await clickButton("選擇關卡");
    await flush();
    await clickButton("Free (1)");
    await flush();
    await clickButton("宅邸殘跡");
    await flush();

    // Preserves TW title & server, displays JP enemy fallback notice and wave enemies
    expect(host.querySelector("button.region")?.textContent).toContain("TW");
    expect(host.textContent).toContain("宅邸殘跡");
    expect(host.textContent).toContain("敵方援引 JP");
    expect(host.textContent).toContain("敵方配置援引 JP 同關卡資料");
    expect(host.textContent).toContain("劍 808");
    expect(host.textContent).toContain("劍 1,007");

    // Solve proceeds using TW context without flagging missing enemy data
    await clickButton("開始試算");
    await flush();
    expect(searchCalls).toHaveLength(1);
    expect(searchCalls[0].context.region).toBe("TW");
    expect(searchCalls[0].context.quest).toBe(93000001);
    expect(searchCalls[0].context.phase).toBe(3);
  });

  it("shows insufficient enemy message only when even JP has no enemies, and hides badge for native data", async () => {
    const renderDetail = async (phaseData) =>
      act(async () => {
        root.render(
          <Phone.Provider value={{ phaseData, dual: false, go: vi.fn() }}>
            <QuestDetail />
          </Phone.Provider>,
        );
      });

    await renderDetail({
      region: "TW",
      quest: { id: 94999999, name: "台服未知關卡", consume: 40 },
      phase: 1,
      enemy_source_region: null,
      stages: [],
      drops: [],
    });
    expect(host.textContent).toContain("台服未知關卡");
    expect(host.textContent).toContain("資料不足（此服及 JP 同關卡皆無敵方資料）");
    expect(host.textContent).not.toContain("敵方配置援引");

    await renderDetail({
      region: "NA",
      quest: { id: 93000001, name: "The Residential Ruin", consume: 3 },
      phase: 3,
      enemy_source_region: null,
      stages: [
        {
          wave: 1,
          enemies: [
            {
              uniqueId: 7,
              name: "Skeleton",
              hp: 808,
              svt: { id: 9930100, className: "saber", attribute: "human" },
            },
          ],
        },
      ],
      drops: [],
    });
    expect(host.textContent).toContain("The Residential Ruin");
    expect(host.textContent).toContain("劍 808");
    expect(host.textContent).not.toContain("敵方配置援引");
    expect(host.textContent).not.toContain("資料不足");
  });
});
