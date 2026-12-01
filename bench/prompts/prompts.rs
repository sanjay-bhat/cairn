// Benchmark: the string work of an AI app. Build a prompt from pieces, then read a
// structured reply back: split, trim, search, change case, parse numbers.
// Compiled to WebAssembly (wasm32-unknown-unknown) and run in the same engine as Cairn.

#[no_mangle]
pub extern "C" fn run(count: i32) -> i64 {
    let mut seed: i64 = 77;
    let labels = ["billing", "bug", "feature", "question"];
    let choices = labels.join(", ");
    let mut total: i64 = 0;
    for i in 0..count {
        seed = seed * 48271 % 2147483647;
        let label = labels[(seed % 4) as usize];
        let confidence = seed % 100;

        let ticket = format!("  Ticket {i}: the {label} page shows error {} when I press Save.  ", seed % 500);
        let prompt = format!("You are a support triage assistant.\nClassify the ticket below as one of: {choices}.\n\n{}\n\nAnswer as label: <label>; confidence: <0-99>; reasons: a|b|c.", ticket.trim());

        let reply = format!("  Label: {} ; confidence: {confidence}; reasons: mentions {label}|error code|needs follow-up  ", label.to_uppercase());
        let mut got_label = String::new();
        let mut got_confidence: i64 = 0;
        let mut reasons: i64 = 0;
        for part in reply.trim().split(';') {
            let piece = part.trim();
            if let Some(colon) = piece.find(':') {
                let key = piece[..colon].trim().to_lowercase();
                let value = piece[colon + 1..].trim();
                if key == "label" {
                    got_label = value.to_lowercase();
                } else if key == "confidence" {
                    got_confidence = value.parse().unwrap_or(0);
                } else if key == "reasons" {
                    reasons = value.split('|').count() as i64;
                }
            }
        }
        let agrees = got_label == label && prompt.contains(&got_label);
        let reworded = prompt.replace("ticket", "issue");
        total += (prompt.len() + reworded.len()) as i64 + got_confidence + reasons + if agrees { 1 } else { 0 };
    }
    total
}
