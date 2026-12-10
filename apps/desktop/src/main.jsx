import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import "./style.css";

function App() {
  const [region, setRegion] = useState("NA");
  const [state, setState] = useState({ busy: true });
  const sequence = useRef(0);
  async function load(selected, refresh) {
    const request = ++sequence.current;
    setState({ busy: true, refresh });
    try {
      const catalog = await invoke(refresh ? "refresh_catalog" : "catalog_status", { region: selected });
      if (sequence.current === request) setState({ catalog });
    } catch (error) {
      if (sequence.current === request) setState({ error: String(error) });
    }
  }
  useEffect(() => { load(region, false); }, [region]);
  const data = state.catalog;
  return <main>
    <header><span className="mark" aria-hidden="true">◇</span><h1>FGO Fast Clear</h1></header>
    <section aria-labelledby="catalog-heading">
      <div className="toolbar"><h2 id="catalog-heading">Game catalog</h2>
        <label>Region <select value={region} onChange={e => setRegion(e.target.value)}>
          {["JP", "NA", "TW", "CN", "KR"].map(r => <option key={r}>{r}</option>)}</select></label>
      </div>
      <div aria-live="polite">
        {state.busy && <p>{state.refresh ? "Downloading regional exports…" : "Reading local catalog…"}</p>}
        {state.error && <p role="alert">{state.error}</p>}
        {data && (data.version ? <>
          <p>Atlas revision <code>{data.version.hash}</code> · {new Date(data.version.timestamp * 1000).toLocaleDateString()}</p>
          <dl>{[["Servants", data.servants], ["Craft Essences", data.equips], ["Wars", data.wars]].map(([label,value]) =>
            <div key={label}><dt>{label}</dt><dd>{value.toLocaleString()}</dd></div>)}</dl>
        </> : <p>Download the {region} catalog to use its game data offline.</p>)}
      </div>
      <button disabled={state.busy} onClick={() => load(region, true)}>{data?.version ? "Check for updates" : "Download catalog"}</button>
    </section>
  </main>;
}
createRoot(document.getElementById("root")).render(<App/>);
