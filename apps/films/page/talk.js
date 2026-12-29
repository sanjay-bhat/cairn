// What the page asks the program, and how an answer is read while it is written.

export const json = async (address, body) => {
  const got = await fetch(address, body && {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!got.ok) throw new Error(await got.text());
  return got.json();
};

/** Puts a sentence to the clerk, and calls `on.tool`, `on.text`, `on.film`, `on.cost` and `on.failed` as each comes. */
export const ask = async (words, on, signal) => {
  const got = await fetch("/ask", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ words }),
    signal,
  });
  if (!got.ok) throw new Error(await got.text());
  // Not `for await`, which Safari hasn't always had for a stream.
  const reader = got.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = "";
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
};
