import { describe, it, expect } from "vitest";
import {
  layout,
  parallelWaves,
  checkpoint,
  importState,
  fallbacks,
} from "./layout.js";
import { inspectBox } from "./box-data.js";

describe("window geometry", () => {
  it.each([
    [399, 479, "PS", 0],
    [400, 479, "LC", 72],
    [655, 360, "LC", 72],
    [656, 360, "LD", 72],
    [732, 412, "LD", 72],
    [844, 390, "LD", 72],
    [915, 412, "LD", 72],
    [932, 430, "LD", 72],
    [599, 480, "P", 0],
    [600, 480, "M", 80],
    [839, 480, "M", 80],
    [840, 480, "T", 80],
    [853, 480, "T", 80],
  ])("%i by %i", (w, h, mode, rail) => {
    expect(layout(w, h)).toMatchObject({ mode, rail });
  });
  it("uses the union per edge and recomputes even without resize", () => {
    expect(layout(680, 390, 25, 0).mode).toBe("LC");
    expect(layout(680, 390, 0, 25).mode).toBe("LC");
    expect(layout(680, 390, 0, 24).mode).toBe("LD");
    for (const page of ["quest", "box", "results"]) {
      for (const h of [400, 480]) {
        const w = h === 400 ? 656 : 664;
        expect(layout(w - 1, h, 0, 0, page).dual).toBe(false);
        expect(layout(w, h, 0, 0, page)).toMatchObject({
          first: 240,
          second: 320,
          dual: true,
        });
      }
    }
  });
  it("measures waves independently of tablet columns", () => {
    expect(parallelWaves(631.99)).toBe(false);
    expect(parallelWaves(632)).toBe(true);
    expect(layout(1199, 800, 0, 0, "results").third).toBe(false);
    expect(layout(1200, 800, 0, 0, "results").third).toBe(true);
    expect(layout(1200, 800, 0, 0, "results", true).third).toBe(false);
  });
});
it("retains explicit selections but no arbitrary data across re-creation", () => {
  const user = { page: "results", route: "detail", dirty: true, index: 2 };
  expect(
    checkpoint({ ...user, token: "synthetic", body: {}, job: {}, draft: {} }),
  ).toEqual(user);
  expect(checkpoint({ page: "results", index: 0 }).route).toBeNull();
  expect(
    checkpoint({ page: "synthetic", route: "synthetic", index: "synthetic" }),
  ).toEqual({ page: "box", route: null, index: null, dirty: false });
});
it("never accepts unknown portable regions or versions", () => {
  const doc = { box_version: 1, region: "JP", servants: [], equips: [] };
  const inspect = (x) =>
    inspectBox(
      new TextEncoder().encode(JSON.stringify({ ...doc, ...x })),
      "portable",
    );
  expect(inspect({ nickname: "synthetic" })).toEqual({ region: "JP" });
  expect(() => inspect({ region: "toString" })).toThrow();
  expect(() => inspect({ box_version: 2 })).toThrow();
});
it("maps only applicable local import steps and offers both fallbacks", () => {
  expect(
    [
      {},
      { busy: "read" },
      { meta: {} },
      { busy: "verify", meta: {} },
      { preview: {} },
      { complete: true },
    ].map(importState),
  ).toEqual(["S0", "S2", "S3", "S4", "S4", "S5"]);
  for (const error of ["E3", "E4", "E5"])
    expect(importState({ error, preview: {} })).toBe(error);
  expect(fallbacks).toEqual(["chaldea", "toplogin"]);
});
