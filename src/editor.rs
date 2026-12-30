//! The text editor: syntax colouring and autocomplete.

use crate::engine::{functions, lexer, parser, value::Value, Context};
use crate::theme::Theme;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};
use lexer::Tok;
use std::collections::HashMap;

type Vars = HashMap<String, Value>;

/// Colours one line. Ranges are byte offsets; anything not covered keeps the normal text colour.
fn highlight(line: &str, vars: &Vars, ctx: &Context, t: &Theme) -> Vec<(std::ops::Range<usize>, Color32)> {
    if line.trim_start().starts_with('#') {
        return vec![(0..line.len(), t.heading)];
    }
    let code_end = lexer::comment_start(line).unwrap_or(line.len());
    let label = lexer::label_len(&line[..code_end]);
    let mut out = vec![(0..label, t.muted)];
    let (toks, _) = lexer::tokenize(&line[label..code_end]);
    for (i, tok) in toks.iter().enumerate() {
        let next = toks.get(i + 1).map(|t| &t.tok);
        let color = match &tok.tok {
            Tok::Num(_) | Tok::Date(..) | Tok::Clock(..) => t.number,
            Tok::Currency(_) => t.unit,
            Tok::Ident(w) if vars.contains_key(w) || next == Some(&Tok::Eq) => t.variable,
            Tok::Ident(_) if next == Some(&Tok::LParen) => t.function,
            Tok::Ident(w) if parser::KEYWORDS.contains(&w.as_str()) || ["sum", "avg", "count"].contains(&w.as_str()) => t.function,
            Tok::Ident(w) if ctx.units.get(w).is_some() => t.unit,
            Tok::Ident(_) => t.text,
            _ => t.muted,
        };
        out.push((label + tok.span.start..label + tok.span.end, color));
    }
    out.push((code_end..line.len(), t.muted));
    out
}

/// Shared by the editor and the results so that both sit on the same line.
pub fn text_format(font_id: FontId, base_size: f32, color: Color32) -> TextFormat {
    TextFormat { font_id, color, line_height: Some(base_size * 1.5), ..Default::default() }
}

pub fn layout(text: &str, vars: &Vars, ctx: &Context, theme: &Theme, font: &FontId, width: f32) -> LayoutJob {
    let mut job = LayoutJob { text: text.to_string(), ..Default::default() };
    job.wrap.max_width = width;
    let mut push = |range: std::ops::Range<usize>, color| {
        if !range.is_empty() {
            let format = text_format(font.clone(), font.size, color);
            job.sections.push(egui::text::LayoutSection { leading_space: 0.0, byte_range: range, format });
        }
    };
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let mut done = 0;
        let body = line.trim_end_matches('\n');
        for (range, color) in highlight(body, vars, ctx, theme) {
            push(start + done..start + range.start, theme.text);
            done = range.end;
            push(start + range.start..start + range.end, color);
        }
        push(start + done..start + line.len(), theme.text);
        start += line.len();
    }
    if text.is_empty() || job.sections.is_empty() {
        let mut job = LayoutJob::single_section(text.to_string(), text_format(font.clone(), font.size, theme.text));
        job.wrap.max_width = width;
        return job;
    }
    job
}

/// An open list of suggestions for the word being typed.
pub struct Completion {
    pub items: Vec<String>,
    pub selected: usize,
    /// Character index where the word starts, and where the cursor was.
    pub start: usize,
    pub end: usize,
}

pub fn complete(text: &str, cursor: usize, vars: &Vars, ctx: &Context) -> Option<Completion> {
    let before: Vec<char> = text.chars().take(cursor).collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if text.chars().nth(cursor).is_some_and(is_word) {
        return None;
    }
    let line: String = before.rsplit(|c| *c == '\n').next().unwrap_or(&[]).iter().collect();
    if lexer::comment_start(&line).is_some() {
        return None;
    }
    let mut start = before.iter().rposition(|c| !is_word(*c)).map_or(0, |i| i + 1);
    while before.get(start).is_some_and(|c| c.is_ascii_digit()) {
        start += 1;
    }
    let word: String = before[start..].iter().collect();
    if word.chars().count() < 2 {
        return None;
    }
    let mut groups: Vec<Vec<String>> = vec![
        vars.keys().cloned().collect(),
        functions::NAMES.iter().map(|n| format!("{n}(")).collect(),
        ctx.plugins.iter().flat_map(|p| p.names().map(|n| format!("{n}("))).collect(),
        ["today", "tomorrow", "yesterday", "until", "between", "total", "average"].map(String::from).into(),
        ctx.units.names().filter(|n| n.chars().count() > 2).map(String::from).collect(),
    ];
    let mut items: Vec<String> = Vec::new();
    for group in &mut groups {
        group.retain(|n| n.starts_with(&word) && !items.contains(n));
        group.sort_by_key(|n| (n.len(), n.clone()));
        items.append(group);
    }
    // The word is already complete, so stay out of the way.
    if items.iter().any(|i| i.trim_end_matches('(') == word) {
        return None;
    }
    items.truncate(7);
    (!items.is_empty()).then_some(Completion { items, selected: 0, start, end: cursor })
}

/// Replaces the typed word with the suggestion and returns the new cursor position.
pub fn accept(text: &mut String, c: &Completion, choice: usize) -> usize {
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let (from, to) = (byte(c.start), byte(c.end));
    let item = &c.items[choice];
    // Don't double the parenthesis when one is already there.
    let item = if text[to..].starts_with('(') { item.trim_end_matches('(') } else { item };
    text.replace_range(from..to, item);
    c.start + item.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn ctx() -> Context {
        Context::new(jiff::Timestamp::UNIX_EPOCH.to_zoned_datetime(jiff::tz::TimeZone::UTC))
    }

    #[test]
    fn layout_covers_every_byte_once() {
        let theme = Theme::new(&Config::default());
        for text in ["", "\n", "a = 5 km // né\n# Títle\n\nRent: 5 § 3\n", "sqrt(é) ° x", "$5 in EUR\n"] {
            let job = layout(text, &Vars::new(), &ctx(), &theme, &FontId::monospace(16.0), 500.0);
            let mut at = 0;
            for s in &job.sections {
                assert_eq!(s.byte_range.start, at, "{text:?}");
                assert!(text.is_char_boundary(s.byte_range.end));
                at = s.byte_range.end;
            }
            assert_eq!(at, text.len());
        }
    }

    #[test]
    fn completes_words() {
        let vars = Vars::from([("price".to_string(), Value::Num(1.0))]);
        let mut text = "é = 2\n3 * pri".to_string();
        let c = complete(&text, text.chars().count(), &vars, &ctx()).unwrap();
        assert_eq!(c.items, ["price"]);
        let cursor = accept(&mut text, &c, 0);
        assert_eq!((text.as_str(), cursor), ("é = 2\n3 * price", 15));
        assert!(complete("price", 5, &vars, &ctx()).is_none());
        assert!(complete("# pri", 5, &vars, &ctx()).is_none());
        assert_eq!(complete("sqr", 3, &vars, &ctx()).unwrap().items[0], "sqrt(");
    }
}
