import { invoke, isTauri } from "@tauri-apps/api/core";
import { onBackButtonPress, exit } from "@tauri-apps/api/app";
import { open as choose, save } from "@tauri-apps/plugin-dialog";
import { open as openFile, writeFile } from "@tauri-apps/plugin-fs";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { selectionFeedback } from "@tauri-apps/plugin-haptics";
import { byteLimit } from "./box-data.js";

export const android = /Android/i.test(navigator.userAgent);
export const call = invoke;
export function tap() {
  if (isTauri() && android) selectionFeedback().catch(() => {});
}
export async function backListener(handler) {
  if (!isTauri() || !android) return () => {};
  const listener = await onBackButtonPress(() => {
    if (!handler()) void exit(0);
  });
  return () => listener.unregister();
}
function cancelled(error) {
  return /cancell?ed/i.test(String(error));
}
export async function pickBytes(extensions, signal) {
  let path;
  try {
    path = await choose({
      multiple: false,
      directory: false,
      filters: [{ name: "Box", extensions }],
    });
  } catch (e) {
    if (cancelled(e)) return null;
    throw new Error("無法開啟系統選檔器");
  }
  if (!path || signal?.aborted) return null;
  const chunks = [];
  let n = 0,
    file;
  try {
    file = await openFile(path, { read: true });
    const buffer = new Uint8Array(256 * 1024);
    try {
      for (;;) {
        signal?.throwIfAborted();
        const count = await file.read(buffer);
        if (!count) break;
        n += count;
        if (n > byteLimit) throw new Error("檔案超過 128 MiB");
        chunks.push(buffer.slice(0, count));
      }
    } finally {
      buffer.fill(0);
    }
    const result = new Uint8Array(n);
    let at = 0;
    for (const part of chunks) {
      result.set(part, at);
      at += part.length;
    }
    return result;
  } catch (e) {
    throw new Error(
      n > byteLimit ? "檔案超過 128 MiB" : "無法讀取檔案，請重新選擇",
    );
  } finally {
    for (const part of chunks) part.fill(0);
    if (file) await file.close();
  }
}
export async function pasteBytes() {
  try {
    const text = await readText();
    if (text?.length > byteLimit) throw new Error("檔案過大");
    return new TextEncoder().encode(text || "");
  } catch {
    throw new Error("無法讀取剪貼簿，請使用系統貼上或選檔");
  }
}
export async function prepare(
  bytes,
  region,
  format,
  account,
  id,
  stage = false,
) {
  const headers = {
    "x-fgo-region": region,
    "x-fgo-format": format,
    "x-fgo-draft": String(id),
  };
  if (account != null) headers["x-fgo-account"] = String(account);
  // Android sends invokes through WebView.postMessage, which carries JSON.
  // Keep the validated UTF-8 document in memory without expanding it into an array of numbers.
  const payload = !bytes
    ? {}
    : android
      ? { document: new TextDecoder("utf-8", { fatal: true }).decode(bytes) }
      : bytes;
  return invoke(stage ? "stage_box" : "prepare_box", payload, { headers });
}
export async function saveFga(file, name) {
  let path;
  try {
    path = await save({
      defaultPath: name,
      filters: android ? [] : [{ name: "FGA", extensions: ["fga"] }],
    });
  } catch (e) {
    if (cancelled(e)) return false;
    throw new Error("無法開啟另存新檔");
  }
  if (!path) return false;
  await writeFile(
    path,
    new TextEncoder().encode(JSON.stringify(file, null, 2)),
  );
  return true;
}
export async function copyText(text) {
  await writeText(text);
  tap();
}

export async function saveBox(region) {
  const json = await invoke("export_portable", { region });
  const path = await save({
    defaultPath: "Box-" + region + ".json",
    filters: [{ name: "JSON", extensions: ["json"] }],
  });
  if (!path) return false;
  await writeFile(path, new TextEncoder().encode(json));
  return true;
}
