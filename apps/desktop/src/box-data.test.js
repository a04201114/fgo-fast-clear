import assert from "node:assert/strict";
import test from "node:test";
import { readFile } from "node:fs/promises";
import { inspectBox, maskedPrefix } from "./box-data.js";

const encode = (value) => new TextEncoder().encode(value);
const marker = "synthetic-private-value";
const regional = new URL(
  "../../../fixtures/import/selected-NA.json",
  import.meta.url,
);

test("the preview masks values, unfamiliar keys and strings crossing the 2 KiB boundary", async () => {
  const fixture = JSON.parse(await readFile(regional, "utf8"));
  const bytes = encode(
    JSON.stringify({
      [marker]: marker,
      session: marker,
      token: marker,
      ...fixture,
      extra: '"\\' + marker.repeat(400),
    }),
  );
  const copy = bytes.slice();
  assert.ok(inspectBox(bytes, "toplogin").preview.includes('"cache"'));
  assert.ok(!maskedPrefix(bytes).includes(marker));
  assert.deepEqual(copy, bytes);
  const truncated = encode('{"secret":"' + "a".repeat(2028) + marker);
  assert.ok(!maskedPrefix(truncated).includes("aaaa"));
});
test("requests and malformed payloads produce fixed messages without their values", () => {
  for (const text of [
    marker,
    JSON.stringify({ request: marker }),
    JSON.stringify({ cache: { updated: { session: marker } } }),
  ]) {
    assert.throws(
      () => inspectBox(encode(text), "toplogin"),
      (e) => !String(e).includes(marker),
    );
  }
});
test("v4 account selection only returns index, region and counts", () => {
  const input = encode(
    JSON.stringify({
      version: 4,
      curUserKey: 1,
      users: [
        { region: "JP", id: marker },
        { region: "TW", name: marker, servants: { 1: {} } },
      ],
    }),
  );
  assert.deepEqual(inspectBox(input, "chaldea"), {
    index: 1,
    accounts: [
      { index: 0, region: "JP", count: 0 },
      { index: 1, region: "TW", count: 1 },
    ],
  });
  const bomInput = encode(
    "\uFEFF" +
      JSON.stringify({
        version: 4,
        appVer: "2.6.2",
        curUserKey: 0,
        users: [
          { region: "tw", servants: { 0: {}, 1: {} } },
          { region: null, servants: {} },
        ],
      }),
  );
  assert.deepEqual(inspectBox(bomInput, "chaldea"), {
    index: 0,
    accounts: [
      { index: 0, region: "TW", count: 2 },
      { index: 1, region: "JP", count: 0 },
    ],
  });
});
test("region hints match the importer and malformed metadata cannot enter the UI", () => {
  const cache = { updated: { userSvt: [], globalUser: [] } };
  const inspect = (doc) => inspectBox(encode(JSON.stringify(doc)), "toplogin");
  assert.equal(inspect({ cache }).region, "NA");
  assert.equal(inspect({ cache, region: "NA" }).region, "NA");
  assert.throws(() => inspect({ cache, region: "TW" }), /標記不一致/);
  for (const region of ["__proto__", [marker], { toString: marker }]) {
    assert.throws(() => inspect({ cache, region }), /未支援的服別/);
  }
  assert.throws(() => inspect({ cache, response: [null] }), /沒有成功/);
});
test("the exported fixture is flat UTF-8 FGA with a three-wave command", async () => {
  const file = JSON.parse(
    new TextDecoder("utf-8", { fatal: true }).decode(
      await readFile(
        new URL("../../../fixtures/fga/three-wave.fga", import.meta.url),
      ),
    ),
  );
  assert.equal(file.autoskill_cmd.split(",#,").length, 3);
  assert.equal(typeof file.battle_config_server, "string");
  assert.ok(
    Object.values(file).every(
      (v) => v === null || typeof v !== "object" || Array.isArray(v),
    ),
  );
});
