// The page. Everything a film or a model says is put on it as text, never as markup.
const at = (query) => document.querySelector(query);
const words = at("#words");
const answer = at("#answer");
const kept = at("#kept");

const made = (tag, kind, text) => {
  const e = document.createElement(tag);
  if (kind) e.className = kind;
  if (text !== undefined) e.textContent = text;
  return e;
};

const film = (f) => {
  const row = made("li");
  const name = made("button", "name", f.title);
  name.type = "button";
  name.title = `Films like ${f.title}`;
  // By its number: two films can have one title.
  name.onclick = () => look(f.title, f.id);
  const like = made("button", "like", f.liked ? "Liked" : "Like");
  like.type = "button";
  like.dataset.film = f.id;
  like.setAttribute("aria-pressed", f.liked);
  like.setAttribute("aria-label", `Like ${f.title}`);
  like.onclick = () => likes(f.id, like.getAttribute("aria-pressed") !== "true");
  const about = [f.year || "year unknown", f.director, f.genres.join(", ")].filter(Boolean).join(" · ");
  row.append(name, made("span", "rating", f.average.toFixed(1)), like, made("span", "about", about));
  return row;
};
const films = (list) => {
  const ul = made("ul", "films");
  ul.append(...list.map(film));
  return ul;
};

const json = async (address, body) => {
  const got = await fetch(address, body && {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!got.ok) throw new Error(await got.text());
  return got.json();
};
const wrong = (e) => answer.append(made("p", "note wrong", `That didn't work: ${e.message}`));

const showKept = (list) => {
  kept.hidden = list.length === 0;
  at("#kept .films").replaceChildren(...list.map(film));
  const ids = new Set(list.map((f) => String(f.id)));
  for (const b of answer.querySelectorAll(".like")) {
    b.setAttribute("aria-pressed", ids.has(b.dataset.film));
    b.textContent = ids.has(b.dataset.film) ? "Liked" : "Like";
  }
};
const likes = (film, liked) => json("/liked", { film, liked }).then(showKept).catch(wrong);

// One question at a time: a new one stops the one before.
let asking = new AbortController();
const begin = () => {
  asking.abort();
  asking = new AbortController();
  answer.replaceChildren();
  return asking.signal;
};

const look = async (title, id) => {
  const signal = begin();
  words.value = title;
  try {
    const found = await json(id === undefined ? `/films?like=${encodeURIComponent(title)}` : `/films?id=${id}`);
    if (signal.aborted) return;
    if (found.film) {
      const h = made("h2", "", found.film.title);
      h.append(" ", made("small", "", `${found.film.year || ""}, and five films like it`));
      answer.append(h, films([found.film]), made("p", "note"), films(found.others));
      if (found.sameName.length > 0) answer.append(made("p", "note namesake", "There is another film of that name."), films(found.sameName));
    } else if (found.others.length > 0) {
      const p = made("p", "note", `“${title}” isn't among the films here. These have names like it. `);
      const ask = made("button", "again", "Ask the model instead");
      ask.type = "button";
      ask.onclick = () => put(title);
      p.append(ask);
      answer.append(p, films(found.others));
    } else {
      put(title);
    }
  } catch (e) {
    if (!signal.aborted) wrong(e);
  }
};

// The answer to a sentence comes as events: what is being looked up, the words, each film.
const put = async (question) => {
  const signal = begin();
  const said = made("p", "said");
  const doing = made("p", "note", "Thinking…");
  const list = films([]);
  answer.append(said, list, doing);
  list.hidden = true;
  const on = {
    // Words before it looks something up aren't the answer, but they were said.
    tool: (d) => { doing.textContent = d; if (said.textContent !== "") said.textContent += "\n"; },
    text: (d) => { doing.textContent = ""; said.textContent += d; },
    film: (d) => { list.hidden = false; list.append(film(JSON.parse(d))); },
    // The last of it. An answer without a word in it says so.
    cost: (d) => {
      if (said.textContent.trim() === "" && !answer.querySelector(".wrong")) doing.textContent = "The model had nothing to say to that. Try it in other words.";
      else doing.remove();
      answer.append(made("p", "cost", d));
    },
    failed: (d) => answer.append(made("p", "note wrong", d)),
  };
  try {
    const got = await fetch("/ask", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ words: question }),
      signal,
    });
    if (!got.ok) throw new Error(await got.text());
    let rest = "";
    // Not `for await`, which Safari hasn't always had for a stream.
    const reader = got.body.pipeThrough(new TextDecoderStream()).getReader();
    for (let read = await reader.read(); !read.done; read = await reader.read()) {
      const events = (rest + read.value).split("\n\n");
      rest = events.pop();
      for (const event of events) {
        let kind = "message";
        const data = [];
        for (const line of event.split("\n")) {
          if (line.startsWith("event: ")) kind = line.slice(7);
          if (line.startsWith("data: ")) data.push(line.slice(6));
        }
        on[kind]?.(data.join("\n"));
      }
    }
  } catch (e) {
    if (signal.aborted) return;
    doing.remove();
    wrong(e);
  }
};

at("#ask").onsubmit = (e) => {
  e.preventDefault();
  if (words.value.trim() !== "") look(words.value.trim());
};
at(".try").onclick = (e) => { words.value = e.target.textContent; put(words.value); };
json("/liked").then(showKept, () => {});
