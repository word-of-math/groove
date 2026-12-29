//! The files people write by hand. Each kind has its own reader, and they all share the same marks:
//! `=` names something, `|` writes a pattern, `-->` connects, and `# ` starts a note.

pub mod color;
pub mod groove;
pub mod profile;
pub mod room;
pub mod theme;

/// A name as a file name: "Friday night" is `friday-night`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The title on the first line that isn't a note, such as "Campfire" in `groove Campfire`.
pub fn title(text: &str, kind: &str) -> Option<String> {
    let line = text.lines().map(|l| groove::without_note(l).trim()).find(|l| !l.is_empty())?;
    let (word, rest) = line.split_once(char::is_whitespace)?;
    (word.eq_ignore_ascii_case(kind) && !rest.trim().is_empty()).then(|| rest.trim().to_string())
}

#[cfg(test)]
mod tests;
