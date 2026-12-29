// The shop's own side of the page: what is pressed, what is in your hand, and what the clerk
// says. The room is drawn in room.js.

import { makeClerk } from "/clerk.js";
import { makeRoom } from "/room.js";
import { play, setHum, setSound, sound } from "/sound.js";
import { ask, json } from "/talk.js";

const at = (which) => document.querySelector(which);
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const [canvas, card, slip, words, hint, tag] = ["#room", "#card", "#slip", "#words", "#hint", "#tag"].map(at);
const HINT = hint.textContent;

const kept = (key, or) => { try { return localStorage.getItem(key) ?? or; } catch { return or; } };
const keep = (key, value) => { try { localStorage.setItem(key, value); } catch { /* nowhere to keep it */ } };

const open = async () => {
  const films = await json("/shelf");
  const byId = new Map(films.map((f) => [f.id, f]));
  const clerk = makeClerk(at("#clerk"));
  const known = new Map(); // what the program said of a film: itself, those like it, its namesakes
  let pile = [];
  let inHand = null;
  let laid = false;
  let asking = null;
  let touched = performance.now();

  // ---- The room, and what is done in it. ----
  const room = makeRoom(canvas, films, {
    touch: () => { touched = performance.now(); if (clerk.mood === "asleep") clerk.mood = "idle"; },
    hover: (film, where) => {
      canvas.classList.toggle("over", film !== null);
      tag.hidden = film === null || where === "held";
      if (!film) return;
      tag.replaceChildren(film.title, Object.assign(document.createElement("small"), { textContent: [film.year || "", film.director].filter(Boolean).join(", ") }));
      if (where === "home") play.tick();
    },
    pick: (film, where) => {
      if (where === "held") { room.flip(); play.whoosh(); } else hold(film);
    },
    toss: (film, kept_) => {
      if (kept_) { at("#keep").getAttribute("aria-pressed") === "true" ? putBack() : at("#keep").click(); return; }
      inHand = null;
      card.hidden = true;
      slip.classList.remove("aside");
      play.whoosh();
      clerk.mood = "cross";
      hint.textContent = `You threw ${film.title}. It’s on the floor. You pick it up.`;
    },
    miss: () => { if (inHand) putBack(); else if (laid) clear(); },
    moved: () => play.swarm(),
    land: (many) => { if (many > 2) play.clack(); },
    // The graphics card gave up. The shop shuts and opens again, or stays shut if it keeps happening.
    lost: () => {
      const again = Date.now() - Number(kept("lost", 0)) > 30_000;
      keep("lost", Date.now());
      at("#opening").textContent = again ? "A power cut. Back in a moment…" : "Another power cut. The quiet version is open.";
      document.body.classList.add("shut");
      setTimeout(() => { if (again) location.reload(); else location.href = "/quiet"; }, 1800);
    },
    horse: () => {
      clerk.mood = "shocked";
      hint.textContent = "You found the horse. That is what a zoetrope is for.";
    },
  });

  const about = async (film) => {
    if (!known.has(film.id)) {
      const found = await json(`/films?id=${film.id}`);
      known.set(film.id, found);
      room.learn(found.film);
    }
    return known.get(film.id);
  };

  const showKeep = () => {
    if (!inHand) return;
    const mine = pile.some((f) => f.id === inHand.id);
    at("#keep").setAttribute("aria-pressed", mine);
    at("#keep").textContent = mine ? "On your pile" : "Keep it";
  };

  const hold = (film) => {
    inHand = film;
    tag.hidden = true;
    room.hold(film.id);
    room.face(film.id);
    play.pull();
    clerk.mood = "idle";
    card.hidden = false;
    // Your hands are full: the slip waits.
    slip.classList.add("aside");
    at("#card h2").textContent = film.title;
    at("#namesake").hidden = true;
    const facts = (cast) => [film.year || "Undated", film.director && `directed by ${film.director}`, cast?.length && `with ${cast.join(", ")}`, film.average && `${film.average.toFixed(1)} out of 10`].filter(Boolean).join(", ");
    at("#card .facts").textContent = `${facts(film.cast)}.`;
    showKeep();
    about(film).then((found) => {
      if (inHand !== film) return;
      at("#card .facts").textContent = `${facts(found.film.cast)}.`;
      if (found.sameName.length > 0) {
        const other = found.sameName[0];
        const b = Object.assign(document.createElement("button"), { type: "button", textContent: `the one from ${other.year || "some other year"}` });
        b.onclick = () => hold(byId.get(other.id));
        at("#namesake").replaceChildren("There is another of that name, ", b, ".");
        at("#namesake").hidden = false;
      }
    }).catch(wrong);
  };
  const putBack = () => {
    inHand = null;
    slip.classList.remove("aside");
    card.hidden = true;
    room.hold(null);
    play.clack();
  };
  const clear = () => { laid = false; room.lay([]); play.clack(); };

  // ---- The slip. ----
  const print = (title) => {
    asking?.abort();
    asking = null;
    slip.classList.remove("torn");
    slip.hidden = false;
    at("#slip-title").textContent = title;
    for (const part of ["#doing", "#said", "#named", "#cost"]) { at(part).replaceChildren(); at(part).classList.remove("wrong"); }
    play.print();
  };
  const wrong = (e) => {
    if (slip.hidden || slip.classList.contains("aside")) print("That didn’t work");
    slip.classList.remove("aside");
    at("#doing").textContent = e.message;
    at("#doing").classList.add("wrong");
    clerk.mood = "cross";
  };
  const name = (film) => {
    const b = document.createElement("button");
    b.type = "button";
    b.append(film.title, Object.assign(document.createElement("span"), { textContent: film.year || "" }));
    b.onclick = () => hold(byId.get(film.id));
    const li = document.createElement("li");
    li.append(b);
    at("#named").append(li);
  };
  const tear = () => {
    asking?.abort();
    asking = null;
    play.tear();
    if (laid) clear();
    if (still) { slip.hidden = true; return; }
    slip.classList.add("torn");
    setTimeout(() => { if (slip.classList.contains("torn")) slip.hidden = true; }, 450);
  };

  const alike = async (film) => {
    try {
      const found = await about(film);
      if (inHand) putBack();
      print(`Five like ${film.title}`);
      found.others.forEach(name);
      at("#cost").textContent = "Worked out here, for nothing.";
      laid = true;
      room.lay(found.others.map((f) => f.id));
      room.say(`like ${film.title}`);
      play.whoosh();
      clerk.mood = "happy";
    } catch (e) { wrong(e); }
  };

  const put = async (question) => {
    if (inHand) putBack();
    if (laid) clear();
    print(`“${question}”`);
    const mine = new AbortController();
    asking = mine;
    const only = (f) => (d) => { if (asking === mine) { touched = performance.now(); f(d); } };
    clerk.mood = "looking";
    at("#doing").textContent = "Thinking…";
    room.find(null);
    let line = "";
    try {
      await ask(question, {
        tool: only((d) => { at("#doing").textContent = d; clerk.mood = "looking"; play.static(); if (line) { line += "\n"; at("#said").textContent = line; } }),
        text: only((d) => { at("#doing").textContent = ""; line += d; at("#said").textContent = line; at(".paper").scrollTop = 1e6; clerk.say(); play.blip(); }),
        film: only((d) => { const film = JSON.parse(d); room.learn(film); name(film); laid = true; room.add(film.id); play.whoosh(); }),
        cost: only((d) => {
          if (!line.trim() && !at("#doing").classList.contains("wrong")) at("#doing").textContent = "The clerk had nothing to say to that. Try it in other words.";
          else if (!at("#doing").classList.contains("wrong")) at("#doing").textContent = "";
          at("#cost").textContent = d;
          at(".paper").scrollTop = 0;
          play.print();
        }),
        failed: only((d) => wrong(new Error(d))),
      }, mine.signal);
      if (asking === mine && clerk.mood !== "cross") clerk.mood = "happy";
    } catch (e) {
      if (asking === mine) wrong(e);
    }
    if (asking === mine) asking = null;
  };

  // ---- Asking. ----
  const plain = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  // A word is matched from its start: "heat" is in Heat and not in Cheats.
  const spelled = new Map(films.map((f) => [f.id, ` ${plain(f.title).replace(/[^\p{L}\p{N}]+/gu, " ")} \n ${plain(f.director)}`]));
  const matching = (text) => { const t = plain(text).replace(/[^\p{L}\p{N}]+/gu, " ").trim(); return t.length < 2 ? null : (f) => spelled.get(f.id).includes(` ${t}`); };
  let typing = 0;
  words.addEventListener("input", () => {
    touched = performance.now();
    clearTimeout(typing);
    typing = setTimeout(() => {
      const which = matching(words.value);
      const many = room.find(which);
      hint.textContent = !which ? HINT : many === 0 ? "No tape or director says that. The clerk may know what you mean." : many === 1 ? "One tape says that. It’s the one sticking out." : `${many.toLocaleString("en")} tapes say that. They’re the ones sticking out.`;
      if (many) play.tick();
    }, 110);
  });
  at("#ask").addEventListener("submit", (e) => {
    e.preventDefault();
    const text = words.value.trim();
    if (!text) return;
    words.blur();
    const t = plain(text);
    const exact = films.filter((f) => plain(f.title) === t).sort((a, b) => b.average - a.average);
    const some = films.filter(matching(text) ?? (() => false));
    hint.textContent = HINT;
    room.find(null);
    if (exact.length > 0) { if (laid) clear(); hold(exact[0]); return; }
    if (some.length > 0 && some.length <= 60) {
      if (inHand) putBack();
      const best = some.sort((a, b) => b.average - a.average).slice(0, 8);
      print(some.length > 8 ? `The best of the ${some.length} that say “${text}”` : some.length === 1 ? `One says “${text}”` : `${some.length} say “${text}”`);
      best.forEach(name);
      at("#cost").textContent = "Found here, for nothing.";
      laid = true;
      room.lay(best.slice(0, 5).map((f) => f.id));
      return;
    }
    if (inHand) putBack();
    json(`/films?like=${encodeURIComponent(text)}`).then((found) => {
      if (found.film) { hold(byId.get(found.film.id)); return; }
      if (found.others.length === 0) { put(text); return; }
      // It reads like a title, and there is none of that name: the clerk isn't asked unless you say so.
      if (laid) clear();
      print(`“${text}” isn’t on the shelves`);
      found.others.forEach(name);
      const b = Object.assign(document.createElement("button"), { type: "button", textContent: "Ask the clerk about it" });
      b.onclick = () => put(text);
      at("#cost").replaceChildren("These have names like it. ", b);
      laid = true;
      room.lay(found.others.map((f) => f.id));
    }).catch(wrong);
  });

  // ---- Your pile. ----
  const showPile = (list) => {
    pile = list;
    // The newest goes on top.
    room.pile([...list].reverse().map((f) => f.id));
    at("#mine").hidden = list.length === 0;
    at("#mine").textContent = `Your pile (${list.length})`;
    showKeep();
  };
  at("#mine").onclick = () => {
    print("Your pile");
    pile.forEach(name);
    at("#cost").textContent = pile.length === 1 ? "One tape. No late fees." : `${pile.length} tapes. No late fees.`;
  };
  at("#keep").onclick = async () => {
    const film = inHand;
    const mine = pile.some((f) => f.id === film.id);
    try {
      showPile(await json("/liked", { film: film.id, liked: !mine }));
      play.clack();
      if (!mine) { clerk.mood = "happy"; if (inHand === film) putBack(); }
    } catch (e) { wrong(e); }
  };
  at("#alike").onclick = () => alike(inHand);
  at("#turn").onclick = () => { room.flip(); play.whoosh(); };
  at("#back").onclick = putBack;
  at("#tear").onclick = tear;

  // ---- What is on the wall. ----
  for (const b of document.querySelectorAll("#orders button")) {
    b.onclick = () => {
      for (const o of document.querySelectorAll("#orders button")) o.setAttribute("aria-pressed", o === b);
      if (room.fallen) tidied();
      room.arrange(b.dataset.by);
      b.scrollIntoView({ block: "nearest", inline: "center" });
    };
  }
  at("#lights").onclick = () => {
    const on = !room.lights_;
    room.lights(on);
    at("#lights").setAttribute("aria-pressed", on);
    document.body.classList.toggle("dark", !on);
    setHum(on);
    play.lever();
    hint.textContent = on ? HINT : "You have a torch. It points where you do.";
  };
  at("#sound").onclick = () => {
    setSound(!sound.on);
    setHum(room.lights_);
    at("#sound").setAttribute("aria-pressed", sound.on);
    play.lever();
  };
  const since = () => {
    const pressed = Number(kept("pressed", 0));
    const days = Math.floor((Date.now() - pressed) / 86_400_000);
    at("#since").textContent = !pressed ? "You never have" : days === 0 ? "You did, today" : days === 1 ? "1 day since you did" : `${days} days since you did`;
  };
  since();
  const tidied = () => { at("#dont span").textContent = "Don’t"; at("#dont").classList.remove("down"); room.tidy(); play.swarm(); hint.textContent = HINT; };
  at("#dont").onclick = () => {
    if (room.fallen) { tidied(); clerk.mood = "happy"; return; }
    if (inHand) putBack();
    if (laid) clear();
    keep("pressed", Date.now());
    since();
    at("#dont").classList.add("down");
    document.body.classList.add("quake");
    setTimeout(() => document.body.classList.remove("quake"), 2900);
    room.quake();
    play.quake();
    clerk.mood = "shocked";
    hint.textContent = "Well, now they’re on the floor. All 4,803 of them.".replace("4,803", films.length.toLocaleString("en"));
    setTimeout(() => { if (room.fallen) at("#dont span").textContent = "Tidy up"; }, 3200);
  };
  at("#rewind").addEventListener("input", (e) => {
    touched = performance.now();
    at("#counter").textContent = e.target.value;
    room.rewind(Number(e.target.value));
    play.tick();
  });

  // ---- Keys, for whoever would rather. ----
  canvas.addEventListener("keydown", (e) => {
    const does = {
      ArrowLeft: () => room.turn(-0.5), ArrowRight: () => room.turn(0.5),
      ArrowUp: () => room.tilt(0.12), ArrowDown: () => room.tilt(-0.12),
      "+": () => room.zoom(-0.3), "=": () => room.zoom(-0.3), "-": () => room.zoom(0.3),
      Enter: () => { const film = room.ahead(); if (film) hold(film); },
    }[e.key];
    if (!does) return;
    e.preventDefault();
    tag.style.transform = "translate(50vw, 42vh) translateX(-50%)";
    touched = performance.now();
    does();
  });
  addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    if (inHand) putBack(); else if (!slip.hidden) tear();
  });
  addEventListener("pointermove", (e) => {
    const b = at("#clerk").getBoundingClientRect();
    clerk.see((e.clientX - b.x - b.width / 2) / 260, (e.clientY - b.y - b.height / 2) / 260);
    const right = e.clientX > innerWidth - 300;
    tag.style.transform = `translate(${e.clientX + (right ? -18 : 18)}px, ${e.clientY + 20}px)${right ? " translateX(-100%)" : ""}`;
  });
  at("#clerk").onclick = () => { clerk.mood = clerk.mood === "cross" ? "shocked" : "cross"; hint.textContent = "Please don’t tap the glass."; };

  // Left alone, the clerk nods off and the shop turns by itself.
  let drawn = 0;
  let measured = 0;
  const idle = (now) => {
    requestAnimationFrame(idle);
    if (now - drawn < 40) return;
    drawn = now;
    if (now - measured > 200) {
      // The room keeps what it shows you clear of what is in front of it.
      measured = now;
      const top = (which) => at(which).getBoundingClientRect().top;
      const narrow = innerWidth <= 760;
      const counter = top("#counter-top");
      const pileFoot = narrow ? counter : at("#mine").hidden ? innerHeight : top("#mine");
      const foot = Math.min(counter - (narrow ? 0 : 40), slip.hidden || inHand ? 1e9 : top("#slip"), narrow && inHand ? top("#card") : 1e9);
      room.band((narrow ? at("#quiet").getBoundingClientRect().bottom + 6 : inHand ? 50 : at("#orders").getBoundingClientRect().bottom + 4) / innerHeight, (foot - 8) / innerHeight, pileFoot / innerHeight);
    }
    clerk.frame(now);
    if (now - touched > 50_000 && !asking && clerk.mood === "idle" && !still) { clerk.mood = "asleep"; room.say("be kind   rewind"); }
    if (clerk.mood === "asleep") room.drift();
  };
  requestAnimationFrame(idle);

  await json("/liked").then(showPile, () => {});
  at("#opening").textContent = "Open";
  setTimeout(() => { document.body.classList.remove("shut"); play.lever(); }, still ? 0 : 500);
  words.placeholder = innerWidth < 760 ? "A title, or a mood" : words.placeholder;
  // For whoever is looking under the counter.
  globalThis.shop = room;
};

open().catch((e) => {
  // No WebGL, or no shelf: the quiet page needs neither.
  at("#opening").textContent = `Shut: ${e.message}. The quiet version is open.`;
  console.error(e);
  setTimeout(() => { location.href = "/quiet"; }, 2500);
});
