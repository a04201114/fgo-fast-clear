// @vitest-environment jsdom
import React, { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { Phone } from "./ui.jsx";
import { ImportPage } from "./Box.jsx";
import { call, prepare } from "./platform.js";

vi.mock("./platform.js", () => ({
  android: true,
  call: vi.fn(),
  prepare: vi.fn(),
  pickBytes: vi.fn(),
  pasteBytes: vi.fn(),
  tap: vi.fn(),
  saveBox: vi.fn(),
}));

let host, root, app;
const render = async (dual = false, recovery) =>
  act(async () => {
    root.render(
      <Phone.Provider value={{ ...app, screen: { dual } }}>
        <ImportPage source="portable" recovery={recovery} />
      </Phone.Provider>,
    );
  });
const click = async (label) =>
  act(async () => {
    [...host.querySelectorAll("button")]
      .find((el) => el.textContent.includes(label))
      .click();
  });
const step = () => host.querySelector("[data-step]").dataset.step;
const meta = { region: "JP", size: 12 },
  preview = { region: "JP", id: 17, servants: 1, equips: 0, items: 0 };
beforeEach(() => {
  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  vi.useFakeTimers();
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  app = {
    region: "JP",
    guard: { current: null },
    ensureCatalog: vi.fn(),
    committed: vi.fn(),
    go: vi.fn(),
  };
  call
    .mockReset()
    .mockImplementation(
      async (op) =>
        ({ begin_box: 17, pick_document: meta, commit_box: 42 })[op],
    );
  prepare.mockReset().mockResolvedValue(preview);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.useRealTimers();
});
it("keeps the SAF step across rotation and commits only after explicit review", async () => {
  await render();
  await click("選擇 Box");
  expect(step()).toBe("S3");
  await render(true);
  expect(step()).toBe("S3");
  await click("解析並匯入");
  expect(step()).toBe("S4");
  expect(app.committed).not.toHaveBeenCalled();
  await render(false);
  await click("確認匯入");
  expect(prepare).toHaveBeenCalledTimes(1);
  expect(app.committed).toHaveBeenCalledWith("JP", preview, 42);
});
it("recovers only a native preview and expires at the original deadline", async () => {
  await render(false, { preview, id: 17, remaining: 1000 });
  expect(step()).toBe("S4");
  await act(async () => vi.advanceTimersByTime(1000));
  expect(step()).toBe("E4");
  expect(call).toHaveBeenCalledWith("discard_box", { id: 17 });
  await click("改用 Chaldea 匯入");
  expect(app.go).toHaveBeenCalledWith("chaldea", { autoPick: true });
});
it("discards a late picker response after cancellation", async () => {
  let resolve;
  call.mockImplementation(async (op) =>
    op === "begin_box"
      ? 17
      : op === "pick_document"
        ? new Promise((done) => (resolve = done))
        : null,
  );
  await render();
  await click("選擇 Box");
  expect(step()).toBe("S2");
  await click("停止");
  await act(async () => resolve(meta));
  expect(step()).toBe("S0");
  expect(prepare).not.toHaveBeenCalled();
});
it.each(["E3", "E5"])(
  "redacts failures, clears state and opens paste after %s",
  async (code) => {
    await render();
    if (code === "E3")
      call.mockRejectedValueOnce(new Error("synthetic-secret"));
    else prepare.mockRejectedValueOnce(new Error("synthetic-secret"));
    await click("選擇 Box");
    if (code === "E5") await click("解析並匯入");
    expect(step()).toBe(code);
    expect(host.textContent).not.toContain("synthetic-secret");
    expect(document.activeElement.tagName).toBe("H3");
    await click("貼上 toplogin");
    expect(app.go).toHaveBeenCalledWith("toplogin", { autoPick: false });
  },
);
it("reports actionable catalog sync and validation reasons without leaking raw text", async () => {
  await render();
  app.ensureCatalog.mockRejectedValueOnce(new Error("raw-network-secret"));
  await click("選擇 Box");
  await click("解析並匯入");
  expect(step()).toBe("E5");
  expect(host.textContent).toContain("無法同步 JP（日服）的 Atlas 圖鑑");
  expect(host.textContent).not.toContain("raw-network-secret");

  await render();
  prepare.mockRejectedValueOnce("E_REGION_MISMATCH");
  await click("選擇 Box");
  await click("解析並匯入");
  expect(step()).toBe("E5");
  expect(host.textContent).toContain("檔案所屬伺服器與目標服別");
});
