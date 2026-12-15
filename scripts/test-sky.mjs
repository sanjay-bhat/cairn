// Tests the home page's real sky: the /sky Pages Function (functions/sky.js), with a fake
// Cloudflare request and a stand-in for Open-Meteo, and the sun and moon of site/sky.js
// against times whose answers are known.
//
//     node scripts/test-sky.mjs
import assert from "node:assert/strict";
import { onRequestGet, weatherFor as wmo } from "../functions/sky.js";
import { skyAt, weatherFor } from "../site/sky.js";

let failed = 0;
async function test(name, fn) {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}\n     ${e.message}`);
  }
}

const weatherReply = (code, isDay) => async (url) => {
  weatherReply.asked = url;
  return new Response(JSON.stringify({ current: { weather_code: code, is_day: isDay } }));
};
const ask = (cf, fetcher) => onRequestGet({ request: { cf } }, fetcher);

await test("the point is rounded to half a degree, and only that goes to Open-Meteo", async () => {
  const r = await ask({ latitude: "51.5072", longitude: "-0.1276", timezone: "Europe/London", country: "GB", city: "London" }, weatherReply(61, 1));
  assert.deepEqual(await r.json(), { timezone: "Europe/London", lat: 51.5, lon: 0, weather: "rain", isDay: true });
  assert.match(weatherReply.asked, /latitude=51\.5&longitude=0&/);
  assert.doesNotMatch(weatherReply.asked, /51\.507|0\.127|London|GB/);
});

await test("cached privately for ten minutes, and no cookie", async () => {
  const r = await ask({ latitude: "40.71", longitude: "-74.01", timezone: "America/New_York" }, weatherReply(0, 0));
  assert.equal(r.headers.get("cache-control"), "private, max-age=600");
  assert.equal(r.headers.get("set-cookie"), null);
  assert.match(r.headers.get("content-type"), /^application\/json/);
});

await test("Open-Meteo down or slow: the place without the weather", async () => {
  const r = await ask({ latitude: "-33.87", longitude: "151.21", timezone: "Australia/Sydney" }, async () => { throw new Error("timed out"); });
  assert.deepEqual(await r.json(), { timezone: "Australia/Sydney", lat: -34, lon: 151 });
  const bad = await ask({ latitude: "1", longitude: "2" }, async () => new Response("no", { status: 503 }));
  assert.deepEqual(await bad.json(), { lat: 1, lon: 2 });
});

await test("no location (local preview, some networks): nothing but what is known", async () => {
  let called = false;
  const r = await ask(undefined, async () => { called = true; });
  assert.deepEqual(await r.json(), {});
  assert.equal(called, false);
  const odd = await ask({ latitude: "abc", longitude: "999", timezone: "UTC" }, async () => { called = true; });
  assert.deepEqual(await odd.json(), { timezone: "UTC" });
  assert.equal(called, false);
});

await test("weather codes become the six skies, and those the landscape's four", () => {
  const sky = Object.fromEntries([0, 1, 2, 3, 45, 48, 51, 61, 67, 71, 77, 80, 82, 85, 95, 99].map((c) => [c, wmo(c)]));
  assert.deepEqual(sky, { 0: "clear", 1: "clear", 2: "cloud", 3: "cloud", 45: "fog", 48: "fog", 51: "rain", 61: "rain",
    67: "rain", 71: "snow", 77: "snow", 80: "rain", 82: "rain", 85: "snow", 95: "storm", 99: "storm" });
  assert.deepEqual(["clear", "cloud", "fog", "rain", "storm", "snow", "hail", undefined].map(weatherFor),
    ["clear", "mist", "mist", "rain", "rain", "snow", null, null]);
});

const at = (iso, lat, lon) => skyAt(lat, lon, new Date(iso));
const near = (got, want, by, what) => assert.ok(Math.abs(got - want) <= by, `${what}: ${got.toFixed(2)}, wanted ${want} ± ${by}`);

await test("the sun: London at midsummer noon and midnight", () => {
  const noon = at("2024-06-21T12:00:00Z", 51.5, 0);
  assert.equal(noon.time, "day");
  near(noon.sun.alt, 62, 1, "altitude"); // 90 - 51.5 + 23.4
  near(noon.sun.x, 0.5, 0.03, "across"); // due south, mid-page
  const night = at("2024-06-21T00:00:00Z", 51.5, 0);
  assert.equal(night.time, "night");
  near(night.sun.alt, -15, 1, "midnight altitude");
});

await test("dawn before noon, dusk after, and the sun rises on the left in the north", () => {
  const morning = at("2024-03-20T06:30:00Z", 51.5, 0), evening = at("2024-03-20T18:30:00Z", 51.5, 0);
  assert.equal(morning.time, "dawn");
  assert.equal(evening.time, "dusk");
  assert.ok(morning.sun.x < 0.3 && evening.sun.x > 0.7, `morning ${morning.sun.x}, evening ${evening.sun.x}`);
});

await test("the south faces north: Sydney's sun rises on the right", () => {
  const noon = at("2024-06-21T02:00:00Z", -33.9, 151.2);
  assert.equal(noon.time, "day");
  near(noon.sun.alt, 32.7, 1, "winter noon altitude"); // 90 - 33.9 - 23.4
  const morning = at("2024-06-20T21:30:00Z", -33.9, 151.2);
  assert.equal(morning.time, "dawn");
  assert.ok(morning.sun.x > 0.7, `morning ${morning.sun.x}`);
});

await test("the moon's phase: new, first quarter (lit on the west side), full", () => {
  near(at("2024-04-08T18:21:00Z", 51.5, 0).moon.lit, 0, 0.02, "new moon");
  const quarter = at("2024-04-15T19:13:00Z", 51.5, 0);
  near(quarter.moon.lit, 0.5, 0.04, "first quarter");
  assert.equal(quarter.moon.litRight, true);
  assert.equal(at("2024-04-15T19:13:00Z", -33.9, 151.2).moon.litRight, false);
  near(at("2024-04-23T23:49:00Z", 51.5, 0).moon.lit, 1, 0.02, "full moon");
});

if (failed) {
  console.log(`\n${failed} failed`);
  process.exit(1);
}
console.log("\nall passed");
