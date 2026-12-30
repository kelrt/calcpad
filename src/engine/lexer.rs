//! Splits one line into tokens. Each token keeps its byte range so the editor can colour it.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(f64),
    /// ISO date such as 2026-12-25.
    Date(i16, i8, i8),
    /// Clock time such as 15:30 or 15:30:10.
    Clock(i8, i8, i8),
    Ident(String),
    /// A currency sign, already mapped to its code.
    Currency(&'static str),
    Op(char), // + - * / % ^
    LParen,
    RParen,
    Comma,
    Eq,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Range<usize>,
}

pub fn currency_sign(c: char) -> Option<&'static str> {
    Some(match c {
        '$' => "USD",
        '€' => "EUR",
        '£' => "GBP",
        '¥' => "JPY",
        '₹' => "INR",
        '₽' => "RUB",
        '₩' => "KRW",
        '₴' => "UAH",
        '₺' => "TRY",
        '₪' => "ILS",
        '₿' => "BTC",
        _ => return None,
    })
}

/// Byte offset where a trailing comment starts (`#` or `//`), if any.
pub fn comment_start(line: &str) -> Option<usize> {
    match (line.find('#'), line.find("//")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Length in bytes of a leading `label:`, colon included. Clock times are not labels.
pub fn label_len(line: &str) -> usize {
    let Some(colon) = line.find(':') else { return 0 };
    let label = line[..colon].trim();
    let is_label = label.starts_with(char::is_alphabetic)
        && !line[colon + 1..].starts_with(|c: char| c.is_ascii_digit())
        && !label.contains(['=', '(', '+', '*', '/']);
    if is_label {
        colon + 1
    } else {
        0
    }
}

fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '°'
}

/// Tokenizes as much as possible; the error describes the first character that was not understood.
pub fn tokenize(src: &str) -> (Vec<Token>, Option<String>) {
    let mut out: Vec<Token> = Vec::new();
    let b = src.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_digit());
    let digits = |mut i: usize| {
        let start = i;
        while digit(i) {
            i += 1;
        }
        i - start
    };
    // One entry per open paren: true when it belongs to a function call.
    let mut parens: Vec<bool> = Vec::new();
    let mut i = 0;
    while let Some(c) = src[i..].chars().next() {
        let start = i;
        let tok = match c {
            c if c.is_whitespace() => {
                i += c.len_utf8();
                continue;
            }
            // Dots after abbreviations ("St. Louis") carry no meaning.
            '.' if !digit(i + 1) && matches!(out.last(), Some(Token { tok: Tok::Ident(_), span }) if span.end == i) => {
                i += 1;
                continue;
            }
            '0' if matches!(b.get(i + 1), Some(b'x' | b'b' | b'o')) => {
                let radix = match b[i + 1] {
                    b'x' => 16,
                    b'b' => 2,
                    _ => 8,
                };
                i += 2;
                while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    i += 1;
                }
                let text = src[start + 2..i].replace('_', "");
                match u64::from_str_radix(&text, radix) {
                    Ok(n) => Tok::Num(n as f64),
                    Err(_) => return (out, Some(format!("bad number '{}'", &src[start..i]))),
                }
            }
            '0'..='9' | '.' => {
                let n = digits(i);
                let at = |i: usize| b.get(i).copied();
                if n == 4 && at(i + 4) == Some(b'-') && digits(i + 5) == 2 && at(i + 7) == Some(b'-') && digits(i + 8) == 2 {
                    i += 10;
                    Tok::Date(
                        src[start..start + 4].parse().unwrap_or(0),
                        src[start + 5..start + 7].parse().unwrap_or(0),
                        src[start + 8..start + 10].parse().unwrap_or(0),
                    )
                } else if (1..=2).contains(&n) && at(i + n) == Some(b':') && digits(i + n + 1) == 2 {
                    let h = src[i..i + n].parse().unwrap_or(99);
                    let m = src[i + n + 1..i + n + 3].parse().unwrap_or(99);
                    i += n + 3;
                    let mut s = 0;
                    if at(i) == Some(b':') && digits(i + 1) == 2 {
                        s = src[i + 1..i + 3].parse().unwrap_or(99);
                        i += 3;
                    }
                    Tok::Clock(h, m, s)
                } else {
                    let grouping = !parens.contains(&true) && (1..=3).contains(&n);
                    i += n;
                    while grouping && at(i) == Some(b',') && digits(i + 1) == 3 {
                        i += 4;
                    }
                    while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b'_') {
                        i += 1;
                    }
                    if matches!(at(i), Some(b'e' | b'E')) {
                        let sign = usize::from(matches!(at(i + 1), Some(b'+' | b'-')));
                        let len = digits(i + 1 + sign);
                        if len > 0 {
                            i += 1 + sign + len;
                        }
                    }
                    let text = src[start..i].replace(['_', ','], "");
                    let Ok(mut n) = text.parse::<f64>() else {
                        return (out, Some(format!("bad number '{}'", &src[start..i])));
                    };
                    for (suffix, factor) in [("k", 1e3), ("M", 1e6), ("bn", 1e9)] {
                        if let Some(rest) = src[i..].strip_prefix(suffix) {
                            if !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                                n *= factor;
                                i += suffix.len();
                                break;
                            }
                        }
                    }
                    Tok::Num(n)
                }
            }
            c if ident_start(c) => {
                while let Some(c) = src[i..].chars().next().filter(|c| ident_start(*c) || c.is_alphanumeric()) {
                    i += c.len_utf8();
                }
                Tok::Ident(src[start..i].to_string())
            }
            '(' => {
                parens.push(matches!(out.last(), Some(Token { tok: Tok::Ident(_), span }) if span.end == i));
                i += 1;
                Tok::LParen
            }
            _ => {
                i += c.len_utf8();
                match c {
                    '+' | '-' | '*' | '/' | '%' | '^' => Tok::Op(c),
                    '−' => Tok::Op('-'),
                    '×' | '·' => Tok::Op('*'),
                    '÷' => Tok::Op('/'),
                    ')' => {
                        parens.pop();
                        Tok::RParen
                    }
                    ',' => Tok::Comma,
                    '=' => Tok::Eq,
                    c => match currency_sign(c) {
                        Some(code) => Tok::Currency(code),
                        None => return (out, Some(format!("unexpected '{c}'"))),
                    },
                }
            }
        };
        out.push(Token { tok, span: start..i });
    }
    (out, None)
}
