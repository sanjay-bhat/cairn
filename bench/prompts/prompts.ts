// Benchmark: the string work of an AI app. Build a prompt from pieces, then read a
// structured reply back: split, trim, search, change case, parse numbers.

export function run(count: number): bigint {
  let seed = 77;
  const labels = ["billing", "bug", "feature", "question"];
  const choices = labels.join(", ");
  let total = 0;
  for (let i = 0; i < count; i++) {
    seed = (seed * 48271) % 2147483647;
    const label = labels[seed % 4];
    const confidence = seed % 100;

    const ticket = `  Ticket ${i}: the ${label} page shows error ${seed % 500} when I press Save.  `;
    const prompt = `You are a support triage assistant.\nClassify the ticket below as one of: ${choices}.\n\n${ticket.trim()}\n\nAnswer as label: <label>; confidence: <0-99>; reasons: a|b|c.`;

    const reply = `  Label: ${label.toUpperCase()} ; confidence: ${confidence}; reasons: mentions ${label}|error code|needs follow-up  `;
    let gotLabel = "";
    let gotConfidence = 0;
    let reasons = 0;
    for (const part of reply.trim().split(";")) {
      const piece = part.trim();
      const colon = piece.indexOf(":");
      if (colon >= 0) {
        const key = piece.slice(0, colon).trim().toLowerCase();
        const value = piece.slice(colon + 1).trim();
        if (key === "label") {
          gotLabel = value.toLowerCase();
        } else if (key === "confidence") {
          const n = Number.parseInt(value, 10);
          gotConfidence = Number.isNaN(n) ? 0 : n;
        } else if (key === "reasons") {
          reasons = value.split("|").length;
        }
      }
    }
    const agrees = gotLabel === label && prompt.includes(gotLabel);
    const reworded = prompt.replaceAll("ticket", "issue");
    total += prompt.length + reworded.length + gotConfidence + reasons + (agrees ? 1 : 0);
  }
  return BigInt(total);
}
