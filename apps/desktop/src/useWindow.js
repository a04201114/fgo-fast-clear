import { useLayoutEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { android, call } from "./platform.js";
import { layout } from "./layout.js";

export const responsive = android || !isTauri();
export function readView() {
  try {
    return responsive ? JSON.parse(localStorage.getItem("view-v3")) : null;
  } catch {
    return null;
  }
}
export function saveView(view) {
  if (responsive)
    try {
      localStorage.setItem("view-v3", JSON.stringify(view));
    } catch {}
}
export function orientation(mode) {
  if (android && isTauri()) return call("screen_mode", { mode });
  return Promise.resolve();
}
export function useWindow(page, full) {
  const [bounds, set] = useState({
    w: innerWidth,
    h: innerHeight,
    l: 0,
    r: 0,
    ime: 0,
    visible: innerHeight,
  });
  useLayoutEffect(() => {
    if (!responsive) return;
    const root = document.documentElement;
    const probe = document.createElement("div");
    probe.className = "insetProbe";
    document.body.append(probe);
    let native = [],
      before = null,
      frame;
    const update = (e) => {
      if (e?.type === "fgo-insets") native = e.detail;
      const css = getComputedStyle(probe);
      const [l, t, r, b] = ["Left", "Top", "Right", "Bottom"].map((key, i) => {
        const value = Math.ceil(
          Math.max(parseFloat(css["padding" + key]) || 0, native[i] || 0),
        );
        root.style.setProperty("--sai-" + key.toLowerCase(), value + "px");
        return value;
      });
      const v = window.visualViewport;
      const ime = Math.max(
        native[4] || 0,
        innerHeight - (v?.height || innerHeight),
      );
      root.style.setProperty("--ime-bottom", ime + "px");
      root.classList.toggle(
        "largeText",
        (native[5] || 1) >= 1.7 ||
          parseFloat(getComputedStyle(root).fontSize) >= 27,
      );
      set({
        w: innerWidth,
        h: innerHeight,
        l,
        r,
        ime,
        visible: innerHeight - t - Math.max(ime, b),
      });
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (ime && document.activeElement?.matches("input")) {
          (
            document.activeElement.closest("label") || document.activeElement
          ).scrollIntoView({ block: "center" });
        } else if (!ime && before) {
          before.el.scrollTop = before.top;
          before = null;
        }
      });
    };
    const focus = (e) => {
      const el = e.target.closest("main,.sheetBody");
      if (el && e.target.matches("input")) before = { el, top: el.scrollTop };
    };
    const key = (e) => {
      if (e.key === "Enter" && e.target.matches("input")) e.target.blur();
    };
    update();
    window.addEventListener("fgo-insets", update);
    orientation(localStorage.getItem("orientation") || "system").catch(
      () => {},
    );
    window.addEventListener("resize", update);
    window.visualViewport?.addEventListener("resize", update);
    document.addEventListener("focusin", focus);
    document.addEventListener("keydown", key);
    return () => {
      probe.remove();
      cancelAnimationFrame(frame);
      window.removeEventListener("fgo-insets", update);
      window.removeEventListener("resize", update);
      window.visualViewport?.removeEventListener("resize", update);
      document.removeEventListener("focusin", focus);
      document.removeEventListener("keydown", key);
    };
  }, []);
  const { w, h, l, r, ime, visible } = bounds;
  return {
    ...layout(responsive ? w : 390, responsive ? h : 640, l, r, page, full),
    ime,
    focusOnly: ime > 0 && visible < 120,
    width: w,
  };
}

const anchors =
  ".choice,details,.panel,.resultCard,.timeline .action,.unitGrid button,.questRow,.sheetBody > *";
export function rememberScroll(el) {
  if (!responsive || !el.dataset.view || !el.clientHeight) return;
  const top = el.getBoundingClientRect().top;
  const index = [...el.querySelectorAll(anchors)].findIndex(
    (node) => node.getBoundingClientRect().bottom > top,
  );
  localStorage.setItem(
    "scroll-" + el.dataset.view,
    JSON.stringify({ index: el.scrollTop ? index : -1, y: el.scrollTop }),
  );
}
export function restoreScroll(el) {
  if (!responsive || !el?.dataset.view || !el.clientHeight) return;
  try {
    const { index, y } =
      JSON.parse(localStorage.getItem("scroll-" + el.dataset.view)) || {};
    const node = el.querySelectorAll(anchors)[index];
    if (node)
      el.scrollTop +=
        node.getBoundingClientRect().top - el.getBoundingClientRect().top;
    else if (y) el.scrollTop = y;
  } catch {}
}
