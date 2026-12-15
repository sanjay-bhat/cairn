// The real sky over the visitor, for the landscape: day or night, where the sun and the moon
// are, and the weather.
//
// `/sky` (functions/sky.js) says roughly where the visitor is, from their connection, and
// what the weather is there. The sun and the moon are placed here, in the browser, from that
// point and the clock. Whenever `/sky` is missing, slow or odd, the landscape keeps the
// visitor's clock and its own weather, as it did before: nothing waits on it.

const RAD = Math.PI / 180;
const TILT = 23.4397 * RAD; // of the Earth's axis

/** Fetches `/sky`, giving up after `ms`. Resolves to the answer, or null: never rejects. */
export async function localSky(ms = 800) {
  try {
    const r = await fetch("/sky", { signal: AbortSignal.timeout(ms), credentials: "omit" });
    if (!r.ok) return null;
    const s = await r.json();
    const ok = (v, lim) => typeof v === "number" && Number.isFinite(v) && Math.abs(v) <= lim;
    return ok(s?.lat, 90) && ok(s?.lon, 180) ? s : null;
  } catch {
    return null;
  }
}

// Low-precision positions, good to a degree or so, after the formulas in Astronomy Answers
// (aa.quae.nl) that SunCalc also follows. Days are counted from noon on 1 January 2000, UTC.
const days = (date) => date.valueOf() / 86400000 - 10957.5;

function sunCoords(d) {
  const m = (357.5291 + 0.98560028 * d) * RAD;
  const centre = (1.9148 * Math.sin(m) + 0.02 * Math.sin(2 * m) + 0.0003 * Math.sin(3 * m)) * RAD;
  const l = m + centre + 102.9372 * RAD + Math.PI; // the sun's longitude along the ecliptic
  return { dec: Math.asin(Math.sin(TILT) * Math.sin(l)), ra: Math.atan2(Math.sin(l) * Math.cos(TILT), Math.cos(l)), m };
}

function moonCoords(d) {
  const l0 = (218.316 + 13.176396 * d) * RAD, m = (134.963 + 13.064993 * d) * RAD, f = (93.272 + 13.22935 * d) * RAD;
  const l = l0 + 6.289 * RAD * Math.sin(m), b = 5.128 * RAD * Math.sin(f);
  return {
    ra: Math.atan2(Math.sin(l) * Math.cos(TILT) - Math.tan(b) * Math.sin(TILT), Math.cos(l)),
    dec: Math.asin(Math.sin(b) * Math.cos(TILT) + Math.cos(b) * Math.sin(TILT) * Math.sin(l)),
    dist: 385001 - 20905 * Math.cos(m), // km
  };
}

/** Altitude above the horizon and azimuth (from south, westward), both in degrees. */
function seen(c, d, lat, lon) {
  const h = (280.16 + 360.9856235 * d + lon) * RAD - c.ra; // the hour angle
  const phi = lat * RAD;
  return {
    alt: Math.asin(Math.sin(phi) * Math.sin(c.dec) + Math.cos(phi) * Math.cos(c.dec) * Math.cos(h)) / RAD,
    az: Math.atan2(Math.sin(h), Math.cos(h) * Math.sin(phi) - Math.tan(c.dec) * Math.cos(phi)) / RAD,
  };
}

/**
 * Across the page, from 0 (left) to 1 (right), for an azimuth: the scene faces the equator,
 * so in the north the sun rises on the left and sets on the right, and in the south the
 * other way round. Two thirds of the horizon fit on the page.
 */
function across(az, lat) {
  const facing = lat >= 0 ? az : ((az + 360) % 360) - 180;
  return Math.min(1, Math.max(0, (facing + 120) / 240));
}

/**
 * The sky at (`lat`, `lon`) at `date`: which of the landscape's four times it is, and where
 * the sun and the moon are (`x` across the page from 0 to 1, `alt` in degrees). The moon
 * also says how much of it is lit (0 to 1) and on which side.
 */
export function skyAt(lat, lon, date = new Date()) {
  const d = days(date);
  const sc = sunCoords(d), mc = moonCoords(d);
  const sun = seen(sc, d, lat, lon), moon = seen(mc, d, lat, lon);
  // How much of the moon is lit, from the angle between it and the sun (SunCalc's way).
  const phi = Math.acos(Math.sin(sc.dec) * Math.sin(mc.dec) + Math.cos(sc.dec) * Math.cos(mc.dec) * Math.cos(sc.ra - mc.ra));
  const inc = Math.atan2(149598000 * Math.sin(phi), mc.dist - 149598000 * Math.cos(phi));
  const angle = Math.atan2(Math.cos(sc.dec) * Math.sin(sc.ra - mc.ra),
    Math.sin(sc.dec) * Math.cos(mc.dec) - Math.cos(sc.dec) * Math.sin(mc.dec) * Math.cos(sc.ra - mc.ra));
  const waxing = angle < 0;
  // The sun high: day. Near the horizon: dawn before noon, dusk after. Well below: night.
  const time = sun.alt >= 12 ? "day" : sun.alt >= -8 ? (sun.az < 0 ? "dawn" : "dusk") : "night";
  return {
    time,
    sun: { x: across(sun.az, lat), alt: sun.alt },
    // A waxing moon is lit on its west side: on the right facing south, the left facing north.
    moon: { x: across(moon.az, lat), alt: moon.alt, lit: (1 + Math.cos(inc)) / 2, litRight: waxing === lat >= 0 },
  };
}

/** `/sky`'s weather as one of the landscape's: clear, mist, snow or rain. */
export function weatherFor(w) {
  return { clear: "clear", cloud: "mist", fog: "mist", rain: "rain", storm: "rain", snow: "snow" }[w] ?? null;
}
