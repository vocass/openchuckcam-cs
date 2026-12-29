// SPDX-License-Identifier: AGPL-3.0-or-later
//! Czech interface: replaces English text as it is drawn. The dictionary is
//! `czech.tsv` (English, a tab, Czech; `\n` for a line break). A file
//! `openchuck-cs.tsv` beside the program adds to it or overrides it. If a file
//! `chybejici-preklady.txt` exists beside the program, untranslated text is
//! appended to it.

use eframe::egui::epaint;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

const BUILT_IN: &str = include_str!("czech.tsv");

/// One `{…}` of a pattern: the text before it and where its value goes.
struct Pattern {
    /// The literal pieces of the English text, one more than the placeholders.
    parts: Vec<String>,
    czech: String,
}

#[derive(Default)]
struct Dictionary {
    exact: BTreeMap<String, String>,
    patterns: Vec<Pattern>,
}

/// Splits a format string into its literal pieces and its placeholders.
fn split(format: &str) -> (Vec<String>, Vec<String>) {
    let mut parts = vec![String::new()];
    let mut holes = Vec::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' if chars.peek() == Some(&c) => {
                chars.next();
                if let Some(last) = parts.last_mut() {
                    last.push(c);
                }
            }
            '{' => {
                let mut hole = String::new();
                for h in chars.by_ref() {
                    if h == '}' {
                        break;
                    }
                    hole.push(h);
                }
                holes.push(hole);
                parts.push(String::new());
            }
            _ => {
                if let Some(last) = parts.last_mut() {
                    last.push(c);
                }
            }
        }
    }
    (parts, holes)
}

fn unescape(s: &str) -> String {
    s.replace("\\n", "\n")
}

impl Dictionary {
    fn add(&mut self, table: &str) {
        for line in table.lines() {
            let Some((english, czech)) = line.split_once('\t') else {
                continue;
            };
            let (english, czech) = (unescape(english), unescape(czech));
            let (parts, holes) = split(&english);
            if holes.is_empty() {
                self.exact.insert(parts.concat(), split(&czech).0.concat());
                continue;
            }
            // A pattern with hardly any words of its own would match anything.
            let letters = parts.iter().flat_map(|p| p.chars());
            if letters.filter(|c| c.is_alphabetic()).count() < 4 {
                continue;
            }
            // The Czech placeholders are numbered by their place in the English.
            let (czech_parts, czech_holes) = split(&czech);
            let mut numbered = String::new();
            let mut next = 0;
            for (i, part) in czech_parts.iter().enumerate() {
                numbered.push_str(part);
                let Some(hole) = czech_holes.get(i) else {
                    continue;
                };
                let index = hole
                    .parse::<usize>()
                    .ok()
                    .or_else(|| {
                        let named = !hole.is_empty() && !hole.starts_with(':');
                        named.then(|| holes.iter().position(|h| h == hole)).flatten()
                    })
                    .unwrap_or(next);
                next += 1;
                numbered.push('\u{1}');
                numbered.push_str(&index.to_string());
                numbered.push('\u{1}');
            }
            self.patterns.push(Pattern {
                parts,
                czech: numbered,
            });
        }
    }

    fn finish(&mut self) {
        // The most specific pattern first; a later line wins among equals.
        self.patterns.reverse();
        self.patterns
            .sort_by_key(|p| std::cmp::Reverse(p.parts.iter().map(String::len).sum::<usize>()));
    }

    /// The whole text if the dictionary knows it, otherwise the pieces it
    /// knows: the lead of a message ("Tool length (…): ") and its sentences.
    fn translate(&self, text: &str, depth: u8) -> Option<String> {
        if let Some(czech) = self.whole(text, depth) {
            return Some(czech);
        }
        if depth > 5 {
            return None;
        }
        // A full stop added after a known message.
        if let Some(body) = text.strip_suffix('.')
            && let Some(czech) = self.whole(body, depth)
        {
            return Some(czech + ".");
        }
        if let Some((head, tail)) = text.split_once("): ")
            && let Some((name, detail)) = head.split_once(" (")
        {
            let new_name = self.whole(name, depth);
            let new_tail = self.translate(tail, depth + 1);
            if new_name.is_some() || new_tail.is_some() {
                let new_detail = self.whole(detail, depth + 1);
                return Some(format!(
                    "{} ({}): {}",
                    new_name.as_deref().unwrap_or(name),
                    new_detail.as_deref().unwrap_or(detail),
                    new_tail.as_deref().unwrap_or(tail)
                ));
            }
        }
        // The longest run of leading sentences that is known, then the rest.
        let ends: Vec<usize> = text.match_indices(". ").map(|(i, _)| i + 1).collect();
        for &end in ends.iter().rev() {
            let (head, rest) = text.split_at_checked(end)?;
            if let Some(czech) = self.whole(head, depth) {
                let after = self.translate(rest, depth + 1);
                return Some(czech + after.as_deref().unwrap_or(rest));
            }
        }
        let (first, rest) = text.split_at_checked(*ends.first()?)?;
        Some(first.to_owned() + &self.translate(rest, depth + 1)?)
    }

    fn whole(&self, text: &str, depth: u8) -> Option<String> {
        if let Some(czech) = self.exact.get(text) {
            return Some(czech.clone());
        }
        // A space before a sentence that follows another one.
        if let Some(rest) = text.strip_prefix(' ')
            && let Some(czech) = self.whole(rest, depth)
        {
            return Some(format!(" {czech}"));
        }
        // Spaces and a trailing colon around a known word.
        let core = text.trim().trim_end_matches(':');
        if !core.is_empty()
            && core != text
            && let Some(czech) = self.exact.get(core)
        {
            return Some(text.replacen(core, czech, 1));
        }
        if depth > 5 {
            return None;
        }
        for pattern in &self.patterns {
            // A short pattern must not swallow a long text: in a sentence its
            // own words have to make up a good part of it.
            let own: usize = pattern.parts.iter().map(String::len).sum();
            if text.len() > 80 && own * 5 < text.len() * 2 {
                continue;
            }
            let Some(values) = matches(&pattern.parts, text) else {
                continue;
            };
            // A value that runs across sentences means the pattern is too wide.
            if values.iter().any(|value| value.contains(". ")) {
                continue;
            }
            let mut out = String::new();
            for (i, piece) in pattern.czech.split('\u{1}').enumerate() {
                if i % 2 == 0 {
                    out.push_str(piece);
                } else if let Some(value) = piece.parse::<usize>().ok().and_then(|n| values.get(n)) {
                    match self.translate(value, depth + 1) {
                        Some(czech) => out.push_str(&czech),
                        None => out.push_str(value),
                    }
                }
            }
            return Some(out);
        }
        None
    }
}

/// The placeholder values if `text` has the shape of `parts`.
fn matches<'a>(parts: &[String], text: &'a str) -> Option<Vec<&'a str>> {
    let (first, rest) = parts.split_first()?;
    let (last, middle) = rest.split_last()?;
    let mut left = text.strip_prefix(first.as_str())?.strip_suffix(last.as_str())?;
    let mut values = Vec::new();
    for part in middle {
        if part.is_empty() {
            values.push("");
            continue;
        }
        let (value, after) = left.split_once(part.as_str())?;
        values.push(value);
        left = after;
    }
    values.push(left);
    Some(values)
}

fn beside_program(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

/// Turns the Czech text on for the whole program.
pub fn install() {
    let mut dictionary = Dictionary::default();
    dictionary.add(BUILT_IN);
    if let Some(Ok(own)) = beside_program("openchuck-cs.tsv").map(std::fs::read_to_string) {
        dictionary.add(own.trim_start_matches('\u{feff}'));
    }
    dictionary.finish();
    let missing = beside_program("chybejici-preklady.txt").filter(|p| p.is_file());
    let seen = Mutex::new(BTreeSet::<String>::new());
    let cache = Mutex::new(BTreeMap::<String, Option<Arc<str>>>::new());
    epaint::translate::set_translator(Box::new(move |text| {
        let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = cache.get(text) {
            return known.clone();
        }
        let czech: Option<Arc<str>> = dictionary.translate(text, 0).map(Into::into);
        if czech.is_none()
            && let Some(path) = &missing
            && text.chars().filter(char::is_ascii_alphabetic).count() > 2
            && seen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(text.to_owned())
            && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path)
        {
            // A lost line only means one string less to translate.
            let _ = writeln!(file, "{}", text.replace('\n', "\\n"));
        }
        // Numbers change every frame; keep the cache from growing for ever.
        if cache.len() > 20_000 {
            cache.clear();
        }
        cache.insert(text.to_owned(), czech.clone());
        czech
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_warning_is_not_garbled_by_short_patterns() {
        let mut d = Dictionary::default();
        d.add(BUILT_IN);
        d.finish();
        let text = "Tool length (tool 'Z1 O-flute 3.175x25', setup 'Setup 1'): tool 104 may be too long to clear the workholding within the Z travel: with the stick-out of 29.300 mm the tool library gives, its tip can rise at most 42.700 mm above the axis, inside the minimum clearance radius of 45.000 mm, so no safe Z clears both the chuck, jaws, headstock or tailstock and the top of the Z travel. Use a shorter tool, and check the clearance over the chuck and the Z travel on your machine before running. The recommended minimum is 45 mm. This must be checked before machining.";
        let czech = d.translate(text, 0).unwrap();
        println!("{czech}");
        assert_eq!(czech.matches("42.700").count(), 1);
        assert_eq!(czech.matches("Z1 O-flute").count(), 1);
        assert!(czech.starts_with("Délka nástroje ("));
        assert!(czech.contains("může být příliš dlouhý"));
        assert!(czech.contains("Doporučené minimum je 45 mm"));
    }

    #[test]
    fn exact_pattern_and_reordered_text() {
        let mut d = Dictionary::default();
        d.add("Save\tUložit\nTool {} of {total}\tZ {total} nástrojů: {0}\nOpen {name}…\tOtevřít {name}…");
        d.finish();
        assert_eq!(d.translate("Save", 0).as_deref(), Some("Uložit"));
        assert_eq!(d.translate("Save:", 0).as_deref(), Some("Uložit:"));
        assert_eq!(
            d.translate("Tool 2 of 5", 0).as_deref(),
            Some("Z 5 nástrojů: 2")
        );
        assert_eq!(d.translate("Open Save…", 0).as_deref(), Some("Otevřít Uložit…"));
        assert_eq!(d.translate("Unknown", 0), None);
    }
}
