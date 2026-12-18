// Disposable image consumer. No production layout, font selection or public endpoints.
// The same synthetic projection is compared locally and after a synthetic JSON round trip.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { chromium } from "playwright-core";

const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM_PATH || "/usr/bin/chromium",
  headless: true,
});
try {
  const page = await browser.newPage({ offline: true, serviceWorkers: "block" });
  const requests = [];
  page.on("request", (request) => requests.push(request.url()));
  const pixels = async (fields) =>
    page.evaluate(async (data) => {
      // Fail closed on excess or malformed fields in the fixed fixture.
      if (
        Object.keys(data).sort().join() !== "description,title" ||
        !Object.values(data).every((x) => typeof x === "string" && x.length <= 80)
      )
        return null;
      const canvas = new OffscreenCanvas(512, 64);
      const ctx = canvas.getContext("2d");
      ctx.fillText(data.title, 0, 16);
      ctx.fillText(data.description, 0, 40);
      const blob = await canvas.convertToBlob({ type: "image/png" });
      return Array.from(new Uint8Array(await blob.arrayBuffer()));
    }, fields);
  const frozen = { title: "Test", description: "<synthetic>" };
  const first = await pixels(frozen);
  assert.deepEqual(first.slice(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
  assert.ok(first.length < 65536);
  assert.deepEqual(await pixels(JSON.parse(JSON.stringify(frozen))), first);
  assert.notDeepEqual(await pixels({ ...frozen, title: "Changed" }), first);
  assert.equal(await pixels({ ...frozen, private: "canary" }), null);
  assert.ok(await pixels({ ...frozen, title: "<img src='https://example.invalid/'>" }));
  assert.deepEqual(requests, []);
  console.log(
    "Isolated PNG projection",
    first.length,
    createHash("sha256").update(Buffer.from(first)).digest("hex"),
  );
} finally {
  await browser.close();
}
