import React, {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
} from "react";
import { classes } from "./box-data.js";

export const Phone = createContext(null);
export const usePhone = () => useContext(Phone);
export function Footer({ children }) {
  return <div className="actionbar">{children}</div>;
}
export function ErrorCard({ children }) {
  return children ? (
    <div className="error" role="alert">
      {children}
    </div>
  ) : null;
}
export function Empty({ title, children }) {
  return (
    <div className="empty">
      <h3>{title}</h3>
      {children && <p>{children}</p>}
    </div>
  );
}
export function Section({ title, children, summary, open }) {
  return (
    <details open={open}>
      <summary>
        <span>{title}</span>
        <small>{summary}</small>
      </summary>
      <div className="sectionBody">{children}</div>
    </details>
  );
}
export function NumberField({ label, value, onChange, min = 0, max = 9999 }) {
  const [warning, warn] = useState(false);
  const set = (v) => {
    warn(Number(v) > max || Number(v) < min);
    onChange(Math.max(min, Math.min(max, Number(v) || 0)));
  };
  return (
    <label className="number">
      <span>{label}</span>
      <span className="stepper">
        <button
          type="button"
          aria-label={"減少" + label}
          onClick={() => set(value - 1)}
        >
          −
        </button>
        <input
          type="number"
          inputMode="numeric"
          enterKeyHint="done"
          min={min}
          max={max}
          value={value ?? ""}
          onChange={(e) => set(e.target.value)}
        />
        <button
          type="button"
          aria-label={"增加" + label}
          onClick={() => set(Number(value) + 1)}
        >
          ＋
        </button>
      </span>
      <button
        className="imeDone"
        type="button"
        onClick={() => document.activeElement.blur()}
      >
        完成
      </button>
      {warning && (
        <small role="alert" className="warning">
          可輸入 {min}–{max}，已調整為範圍內數值。
        </small>
      )}
    </label>
  );
}
export function Avatar({ unit, region, ce = false }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [unit?.id, region]);
  if (!unit)
    return (
      <span className="portrait fallback" aria-label="空位">
        —
      </span>
    );
  const url = unit.face?.startsWith("https://static.atlasacademy.io/")
    ? unit.face
    : null;
  return (
    <span className={"portrait " + (unit.className || "extra")}>
      {failed || !url ? (
        <b aria-label={unit.name}>
          {ce ? "禮" : classes[unit.className] || "Ex"}
        </b>
      ) : (
        <img
          loading="lazy"
          referrerPolicy="no-referrer"
          src={url}
          onError={() => setFailed(true)}
          alt={unit.name}
        />
      )}
    </span>
  );
}
export function DialogSheet({ sheet, close }) {
  const el = useRef(null),
    pos = useRef(null);
  const [full, expand] = useState(false);
  useEffect(() => {
    if (!sheet) return;
    const focus = document.activeElement;
    expand(false);
    el.current?.focus();
    return () => {
      if (focus instanceof HTMLElement && focus.isConnected) focus.focus();
    };
  }, [sheet]);
  if (!sheet) return null;
  function trap(e) {
    if (e.key !== "Tab") return;
    const items = [
      ...el.current.querySelectorAll(
        'button:not(:disabled),input,select,[tabindex="0"]',
      ),
    ];
    if (!items.length) return;
    if (
      e.shiftKey &&
      (document.activeElement === items[0] ||
        document.activeElement === el.current)
    ) {
      e.preventDefault();
      items.at(-1).focus();
    } else if (!e.shiftKey && document.activeElement === items.at(-1)) {
      e.preventDefault();
      items[0].focus();
    }
  }
  return (
    <div
      className={"shade " + (sheet.title === "切換服別" ? "anchored" : "")}
      onClick={close}
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-labelledby="sheetTitle"
        tabIndex={-1}
        ref={el}
        onKeyDown={trap}
        className={"sheet " + (full ? "expanded" : "")}
        onClick={(e) => e.stopPropagation()}
      >
        <button
          className="grip"
          aria-label="調整面板高度"
          onClick={() => expand(!full)}
          onPointerDown={(e) => {
            pos.current = e.clientY;
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerUp={(e) => {
            if (pos.current != null && Math.abs(e.clientY - pos.current) > 35) {
              expand(e.clientY < pos.current);
              e.preventDefault();
            }
            pos.current = null;
          }}
        >
          <i />
        </button>
        <header>
          <h2 id="sheetTitle">{sheet.title}</h2>
          <button aria-label="關閉" onClick={close}>
            ×
          </button>
        </header>
        <div className="sheetBody">{sheet.body}</div>
      </section>
    </div>
  );
}
export function SyncCard() {
  const a = usePhone();
  return (
    <div className="syncCard">
      <div>
        <strong>Atlas Academy 圖鑑</strong>
        <small>
          {a.catalog?.version
            ? "版本 " + a.catalog.version.hash
            : "此服尚未下載資料"}
        </small>
      </div>
      <button disabled={a.loading} onClick={() => a.refresh()}>
        {a.loading ? "載入中…" : a.catalog?.version ? "檢查更新" : "同步圖鑑"}
      </button>
    </div>
  );
}
export function Choice({ title, detail, icon, onClick, featured = false }) {
  return (
    <button
      className={"choice " + (featured ? "featured" : "")}
      onClick={onClick}
    >
      <span aria-hidden="true" className="choiceIcon">
        {icon}
      </span>
      <span>
        <strong>{title}</strong>
        <small>{detail}</small>
      </span>
      <b aria-hidden="true">›</b>
    </button>
  );
}
