// The History pages' script: the search box on /history/, and the story's page turning.
// The pages are complete without it; this adds what needs a script. The search itself is
// search.mjs, which this only connects to the page.

import { KINDS, LIMITS, parseIndex, renderResults, search, summary } from "./search.mjs";

const root = document.documentElement;
const theme = document.getElementById("theme");
if (theme) {
  theme.addEventListener("click", () => {
    root.dataset.theme = root.dataset.theme === "light" ? "dark" : "light";
    try { localStorage.setItem("cairn-theme", root.dataset.theme); } catch { /* private mode */ }
  });
}

// ------------------------------------------------------------------------------ search

const box = document.getElementById("q");
if (box) {
  const list = document.getElementById("results");
  const status = document.getElementById("status");
  const chips = document.getElementById("kinds");
  const where = box.dataset.index || "search-index.json";
  let entries = null, state = "idle", kind = null, timer = 0;

  box.maxLength = LIMITS.query;
  box.disabled = false;

  const draw = () => {
    try {
      const found = search(entries ?? [], box.value, { kind });
      if (state === "ready") renderResults(document, list, found);
      status.textContent = summary(found, state === "ready" || state === "idle" ? "" : state);
      // The address keeps the query after `#`, the part browsers don't send to a server.
      const want = found.query.trim() ? "#q=" + encodeURIComponent(found.query.trim()) : "";
      if (want !== location.hash && (want || location.hash.startsWith("#q="))) {
        history.replaceState(null, "", want || location.pathname + location.search);
      }
    } catch {
      state = "broken";
      status.textContent = summary({ terms: [], query: "" }, "broken");
    }
  };

  const load = async () => {
    if (state !== "idle") return;
    state = "loading";
    draw();
    try {
      const reply = await fetch(where, { credentials: "omit" });
      if (!reply.ok) throw new Error("no index");
      const read = parseIndex(await reply.text());
      if (!read.ok) throw new Error(read.why);
      entries = read.entries;
      state = "ready";
      // A kind the index has nothing of (no journal yet, say) doesn't get a button.
      const has = new Set(entries.map((entry) => entry.kind));
      for (const chip of chips.children) chip.hidden = Boolean(chip.dataset.kind) && !has.has(chip.dataset.kind);
    } catch {
      entries = null;
      state = "broken";
    }
    draw();
  };

  for (const [id, name] of [[null, "Everything"], ...KINDS]) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.textContent = name;
    if (id) chip.dataset.kind = id;
    chip.setAttribute("aria-pressed", id === null ? "true" : "false");
    chip.addEventListener("click", () => {
      kind = id;
      for (const other of chips.children) other.setAttribute("aria-pressed", other === chip ? "true" : "false");
      draw();
    });
    chips.appendChild(chip);
  }

  box.addEventListener("focus", load, { once: true });
  box.addEventListener("input", () => {
    load();
    clearTimeout(timer);
    timer = setTimeout(draw, 80);
  });
  box.form?.addEventListener("submit", (event) => { event.preventDefault(); draw(); });

  // A link that carries a query: `#q=typed%20holes`. Read as text, cut to length.
  const fromHash = () => {
    if (!location.hash.startsWith("#q=")) return;
    let text = "";
    try { text = decodeURIComponent(location.hash.slice(3, 3 + LIMITS.query * 9)); } catch { return; }
    box.value = text.slice(0, LIMITS.query);
    load();
  };
  fromHash();
  addEventListener("hashchange", () => { if (location.hash.slice(3) !== encodeURIComponent(box.value.trim())) fromHash(); });
}

// ------------------------------------------------------------------------------- story

const panels = [...document.querySelectorAll(".panel")];
if (panels.length) {
  // A panel plays its drawing when it comes into view. Without a script, or for a visitor
  // who asked for less motion, the stylesheet shows every panel finished.
  if ("IntersectionObserver" in window) {
    root.classList.add("anim");
    const seen = new IntersectionObserver((items) => {
      for (const item of items) {
        if (item.isIntersecting) {
          item.target.classList.add("seen");
          seen.unobserve(item.target);
        }
      }
    }, { threshold: 0.3 });
    for (const panel of panels) seen.observe(panel);
  }

  // Page turning: the two buttons, and the arrow keys when nothing else wants them.
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const current = () => {
    let best = 0, nearest = Infinity;
    panels.forEach((panel, i) => {
      const d = Math.abs(panel.getBoundingClientRect().top - 80);
      if (d < nearest) { nearest = d; best = i; }
    });
    return best;
  };
  const turn = (by) => {
    const next = panels[Math.max(0, Math.min(panels.length - 1, current() + by))];
    next.scrollIntoView({ behavior: calm.matches ? "auto" : "smooth", block: "start" });
    next.focus({ preventScroll: true });
  };
  document.getElementById("prev")?.addEventListener("click", () => turn(-1));
  document.getElementById("next")?.addEventListener("click", () => turn(1));
  const pager = document.getElementById("pager");
  if (pager) pager.hidden = false;
  addEventListener("keydown", (event) => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const tag = event.target?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (event.key === "ArrowRight" || event.key === "j") turn(1);
    else if (event.key === "ArrowLeft" || event.key === "k") turn(-1);
  });
}
