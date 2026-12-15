// GET /sky: the sky over the visitor, roughly, for the home page's landscape.
//
// A Cloudflare Pages Function. Cloudflare already knows roughly where a connection comes
// from (`request.cf`), so nothing is asked of a third party to find it. The point is rounded
// to half a degree (about 50 km) before it is used for anything, and that rounded point is
// all that goes to Open-Meteo for the weather. Nothing is logged, stored or set as a cookie,
// and the answer is cached only in the visitor's own browser, for ten minutes.
//
// Answers { timezone, lat, lon, weather, isDay }. Any of them can be missing (no location,
// Open-Meteo slow or down); the page falls back to the visitor's clock for what's missing.

const WEATHER_TIMEOUT_MS = 600;

/** Half a degree: coarse enough to say which sky, not which town. */
export const coarse = (v) => Math.round(v * 2) / 2;

/** Open-Meteo's WMO weather code, as one of the six skies the page knows. */
export function weatherFor(code) {
  if (code <= 1) return "clear";
  if (code <= 3) return "cloud";
  if (code === 45 || code === 48) return "fog";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "snow";
  if (code >= 95) return "storm";
  if (code >= 51 && code <= 82) return "rain";
  return null;
}

async function currentWeather(lat, lon, fetcher) {
  const url = `https://api.open-meteo.com/v1/forecast?latitude=${lat}&longitude=${lon}&current=weather_code,is_day`;
  try {
    // Cached at Cloudflare's edge for ten minutes: one call per rounded point, not per visit.
    const r = await fetcher(url, { signal: AbortSignal.timeout(WEATHER_TIMEOUT_MS), cf: { cacheTtl: 600, cacheEverything: true } });
    if (!r.ok) return {};
    const now = (await r.json())?.current ?? {};
    const weather = typeof now.weather_code === "number" ? weatherFor(now.weather_code) : null;
    return { ...(weather && { weather }), ...(now.is_day === 0 || now.is_day === 1 ? { isDay: now.is_day === 1 } : {}) };
  } catch {
    return {};
  }
}

// `fetcher` is for the tests; called through a wrapper so `fetch` keeps its own `this`.
export async function onRequestGet({ request }, fetcher = (...a) => fetch(...a)) {
  const cf = request.cf ?? {};
  const lat = Number.parseFloat(cf.latitude), lon = Number.parseFloat(cf.longitude);
  const body = {};
  if (typeof cf.timezone === "string" && cf.timezone) body.timezone = cf.timezone;
  if (Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180) {
    body.lat = coarse(lat);
    body.lon = coarse(lon);
    Object.assign(body, await currentWeather(body.lat, body.lon, fetcher));
  }
  return new Response(JSON.stringify(body), {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "private, max-age=600",
      "X-Content-Type-Options": "nosniff",
    },
  });
}
