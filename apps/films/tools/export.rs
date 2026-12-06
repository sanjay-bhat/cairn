// Writes the films the Rust version of the recommender reads, as the Cairn version's data.
//
// The loading code below is copied unchanged from the Rust version
// (github.com/sanjay-bhat/film_recommendation_engine, src/recommend.rs, MIT licence, with
// its JSON reader fixed to read names after a number value and to read escapes), so
// the Cairn version sees exactly the films the Rust version does, quirks included: that
// reader splits the file into lines first, so a quoted field with a line break in it
// becomes rows of its own, and those rows are films to it too.
//
//   rustc -O apps/films/tools/export.rs -o target/films-export
//   target/films-export <folder with tmdb_5000_movies.csv and tmdb_5000_credits.csv> apps/films/src/data
//
// The data comes from TMDb (themoviedb.org) through its Kaggle export, "TMDB 5000 Movie
// Dataset". This product uses the TMDb API but is not endorsed or certified by TMDb.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;

fn read_csv(path: &str) -> Result<Vec<HashMap<String, String>>, String> {
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut lines = content.lines();
    let header_line = lines.next().ok_or("Empty CSV")?;
    let headers = parse_csv_line(header_line);

    let mut rows = Vec::new();
    for line in lines {
        if line.trim().is_empty() { continue; }
        let values = parse_csv_line(line);
        let mut row = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            if i < values.len() {
                row.insert(h.clone(), values[i].clone());
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    current.push('"');
                    i += 1;
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.clone());
            current.clear();
        } else {
            current.push(ch);
        }
        i += 1;
    }
    fields.push(current);
    fields
}

fn extract_names_from_json(json_str: &str) -> Vec<String> {
    let mut names = Vec::new();
    let trimmed = json_str.trim();
    if !trimmed.starts_with('[') { return names; }

    let mut depth = 0;
    let mut in_str = false;
    let mut escape = false;
    let mut current_key = String::new();
    let mut current_val = String::new();
    let mut reading_key = false;
    let mut reading_val = false;
    let mut found_name_key = false;
    // A `\\uXXXX` escape: how many hex digits have been read, and their value so far; and
    // the first half of a surrogate pair, waiting for its second.
    let mut hex: Option<(u32, u32)> = None;
    let mut high: Option<u32> = None;

    for ch in trimmed.chars() {
        // An escape stands for one character of the key or value being read.
        let decoded = if let Some((n, v)) = hex {
            let v = v * 16 + ch.to_digit(16).unwrap_or(0);
            if n < 3 { hex = Some((n + 1, v)); continue; }
            hex = None;
            match (high.take(), v) {
                (None, 0xD800..=0xDBFF) => { high = Some(v); continue; }
                (Some(h), 0xDC00..=0xDFFF) => {
                    char::from_u32(0x10000 + ((h - 0xD800) << 10) + (v - 0xDC00))
                }
                (_, v) => char::from_u32(v),
            }
            .unwrap_or('\u{FFFD}')
        } else if escape {
            escape = false;
            match ch {
                'u' => { hex = Some((0, 0)); continue; }
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                other => other,
            }
        } else {
            if ch == '\\' && in_str { escape = true; continue; }
            '\0'
        };
        if decoded != '\0' {
            if reading_key { current_key.push(decoded); }
            else if reading_val { current_val.push(decoded); }
            continue;
        }

        if ch == '"' && !escape {
            if !in_str {
                in_str = true;
                if reading_key || reading_val { /* continue */ }
            } else {
                in_str = false;
                if reading_key {
                    reading_key = false;
                    found_name_key = current_key == "name";
                    current_key.clear();
                } else if reading_val && found_name_key {
                    names.push(current_val.clone());
                    current_val.clear();
                    reading_val = false;
                    found_name_key = false;
                } else {
                    current_val.clear();
                    reading_val = false;
                }
            }
            continue;
        }

        if in_str {
            if reading_key { current_key.push(ch); }
            else if reading_val { current_val.push(ch); }
            continue;
        }

        match ch {
            '{' => { depth += 1; }
            // A value that isn't a string (`"id": 28`) never reaches a closing quote, so the
            // end of the pair is what says the value is over.
            '}' => { depth -= 1; found_name_key = false; reading_val = false; }
            ':' if depth > 0 => { reading_val = true; }
            ',' if depth > 0 => { found_name_key = false; reading_val = false; }
            _ => {}
        }

        if ch == '"' || (depth > 0 && !in_str && (ch == '{' || ch == ',')) {
            if !reading_val { reading_key = true; }
        }
    }
    names
}

fn pipe_names(json_str: &str) -> String {
    extract_names_from_json(json_str).join("|")
}

fn get_director(json_str: &str) -> String {
    let trimmed = json_str.trim();
    if !trimmed.starts_with('[') { return String::new(); }

    let mut in_str = false;
    let mut escape = false;
    let mut depth = 0;
    let mut objects: Vec<String> = Vec::new();
    let mut current_obj = String::new();

    for ch in trimmed.chars() {
        if escape { escape = false; current_obj.push(ch); continue; }
        if ch == '\\' { escape = true; current_obj.push(ch); continue; }
        if ch == '"' { in_str = !in_str; current_obj.push(ch); continue; }
        if in_str { current_obj.push(ch); continue; }

        match ch {
            '{' => { depth += 1; current_obj.push(ch); }
            '}' => {
                depth -= 1;
                current_obj.push(ch);
                if depth == 0 {
                    objects.push(current_obj.clone());
                    current_obj.clear();
                }
            }
            _ => { if depth > 0 { current_obj.push(ch); } }
        }
    }

    for obj in &objects {
        if obj.contains("\"job\"") && obj.contains("\"Director\"") {
            let names = extract_names_from_json(&format!("[{}]", obj));
            if let Some(name) = names.first() {
                return name.clone();
            }
        }
    }
    String::new()
}

fn get_cast_member(json_str: &str, index: usize) -> String {
    let names = extract_names_from_json(json_str);
    names.get(index).cloned().unwrap_or_default()
}

fn build_films(movies: &[HashMap<String, String>], credits: &[HashMap<String, String>]) -> Vec<Film> {
    let mut films = Vec::with_capacity(movies.len());
    for (i, m) in movies.iter().enumerate() {
        let year = m.get("release_date")
            .and_then(|rd| if rd.len() >= 4 { rd[..4].parse().ok() } else { None })
            .unwrap_or(0);
        let va = m.get("vote_average").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let vc = m.get("vote_count").and_then(|v| v.parse().ok()).unwrap_or(0);

        let empty = HashMap::new();
        let c = credits.get(i).unwrap_or(&empty);

        films.push(Film {
            tmdb_id: m.get("id").and_then(|v| v.parse().ok()).unwrap_or(0),
            title: m.get("title").cloned().unwrap_or_default(),
            genres: pipe_names(m.get("genres").unwrap_or(&"[]".to_string())),
            plot_keywords: pipe_names(m.get("keywords").unwrap_or(&"[]".to_string())),
            director: get_director(c.get("crew").unwrap_or(&"[]".to_string())),
            actor1: get_cast_member(c.get("cast").unwrap_or(&"[]".to_string()), 0),
            actor2: get_cast_member(c.get("cast").unwrap_or(&"[]".to_string()), 1),
            actor3: get_cast_member(c.get("cast").unwrap_or(&"[]".to_string()), 2),
            year,
            vote_average: va,
            vote_count: vc,
        });
    }
    films
}

#[allow(dead_code)]
struct Film {
    tmdb_id: i32,
    title: String,
    genres: String,
    plot_keywords: String,
    director: String,
    actor1: String,
    actor2: String,
    actor3: String,
    year: i32,
    vote_average: f64,
    vote_count: i32,
}


/// The most text one Cairn string literal may hold, with room to spare.
const PIECE: usize = 60 * 1024;
/// The most a Cairn source file may hold is 2 MB; these stay well under it.
const PIECES_PER_FILE: usize = 6;

fn field(s: &str) -> &str {
    assert!(
        !s.contains('\t') && !s.contains('\n') && !s.contains("\"\"\""),
        "a field holds a tab, a line break or three quotes: {:?}", s
    );
    s
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let (dir, out) = (&args[1], &args[2]);
    let movies = read_csv(&format!("{dir}/tmdb_5000_movies.csv")).expect("movies");
    let credits = read_csv(&format!("{dir}/tmdb_5000_credits.csv")).expect("credits");
    let films = build_films(&movies, &credits);
    // One film to a line, its fields between tabs.
    let mut lines = Vec::new();
    for f in &films {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            f.tmdb_id,
            field(&f.title),
            field(&f.genres),
            field(&f.plot_keywords),
            field(&f.director),
            field(&f.actor1),
            field(&f.actor2),
            field(&f.actor3),
            f.year,
            f.vote_average,
            f.vote_count
        ));
    }
    let mut pieces: Vec<String> = Vec::new();
    let mut cur = String::new();
    for l in lines {
        if cur.len() + l.len() + 1 > PIECE {
            pieces.push(std::mem::take(&mut cur));
        }
        cur.push_str(&l);
        cur.push('\n');
    }
    pieces.push(cur);
    fs::create_dir_all(out).unwrap();
    let files = pieces.chunks(PIECES_PER_FILE).count();
    for (n, chunk) in pieces.chunks(PIECES_PER_FILE).enumerate() {
        let mut text = String::from(
            "// Made by apps/films/tools/export.rs from TMDb's data: don't edit by hand.\n// This product uses the TMDb API but is not endorsed or certified by TMDb.\n",
        );
        for (k, piece) in chunk.iter().enumerate() {
            let index = n * PIECES_PER_FILE + k;
            text.push_str(&format!("\nlet Part{index:02} = \"\"\"\n{piece}\"\"\";\n"));
        }
        let path = format!("{out}/part{n}.crn");
        fs::File::create(&path).unwrap().write_all(text.as_bytes()).unwrap();
    }
    // Every piece, in order.
    let names: Vec<String> = (0..pieces.len()).map(|i| format!("Part{i:02}")).collect();
    let all = format!(
        "// Made by apps/films/tools/export.rs: don't edit by hand.\n\n/// Every film, one to a line, its fields between tabs, in the pieces a string literal can\n/// hold.\nList<string> Pieces() => [{}];\n",
        names.join(", ")
    );
    fs::File::create(format!("{out}/pieces.crn"))
        .unwrap()
        .write_all(all.as_bytes())
        .unwrap();
    eprintln!("{} films in {} pieces, {} files", films.len(), pieces.len(), files);
}
