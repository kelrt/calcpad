//! Recursive-descent parser that evaluates as it goes.
//!
//!   expr   = sum (("in" | "to" | "as") target | ("+" | "-") term)*
//!   sum    = term (("+" | "-") term)*
//!   term   = unary (("*" | "/" | "%" | "of" | "on" | "off" | ...) unary)*
//!   unary  = "-" unary | power
//!   power  = atom ("^" unary)?
//!   atom   = number unit? | date | time | name | name "(" args ")" | "(" expr ")"

use super::lexer::{Tok, Token};
use super::units::{Unit, TIME};
use super::value::{Res, Value};
use super::{functions, places, Context, Env};
use jiff::civil::{date, time, Date, Weekday};
use jiff::tz::TimeZone;
use jiff::ZonedDateTime;

/// Words with a meaning of their own; they never name a unit after a number.
pub const KEYWORDS: &[&str] = &[
    "of", "on", "off", "in", "to", "as", "into", "from", "after", "before", "ago", "until", "till", "since", "between",
    "and", "mod", "per", "plus", "minus", "times", "divided", "by", "today", "tomorrow", "yesterday", "now", "time",
    "next", "last", "ans", "total", "average", "am", "pm",
];

const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
    "december",
];
const DAYS: [(&str, Weekday); 7] = [
    ("monday", Weekday::Monday),
    ("tuesday", Weekday::Tuesday),
    ("wednesday", Weekday::Wednesday),
    ("thursday", Weekday::Thursday),
    ("friday", Weekday::Friday),
    ("saturday", Weekday::Saturday),
    ("sunday", Weekday::Sunday),
];

fn month(name: &str) -> Option<i8> {
    let n = name.to_lowercase();
    let hit = |m: &str| m == n || (n.len() == 3 && m.starts_with(&n)) || (n == "sept" && m == "september");
    MONTHS.iter().position(|m| hit(m)).map(|i| i as i8 + 1)
}

pub struct Parser<'a> {
    pub toks: &'a [Token],
    pub pos: usize,
    pub env: &'a mut Env,
    pub ctx: &'a Context,
    /// Nested parentheses, limited so that a pasted wall of "(" can't overflow the stack.
    pub depth: usize,
}

impl Parser<'_> {
    fn at(&self, n: usize) -> Option<&Tok> {
        self.toks.get(self.pos + n).map(|t| &t.tok)
    }

    fn word_at(&self, n: usize) -> Option<&str> {
        match self.at(n) {
            Some(Tok::Ident(s)) => Some(s),
            _ => None,
        }
    }

    fn is_word(&self, n: usize, options: &[&str]) -> bool {
        self.word_at(n).is_some_and(|w| options.contains(&w) && !self.env.vars.contains_key(w))
    }

    fn eat_word(&mut self, options: &[&str]) -> bool {
        let hit = self.is_word(0, options);
        self.pos += usize::from(hit);
        hit
    }

    fn eat_op(&mut self, op: char) -> bool {
        let hit = self.at(0) == Some(&Tok::Op(op));
        self.pos += usize::from(hit);
        hit
    }

    fn today(&mut self) -> Date {
        self.now().date()
    }

    fn now(&mut self) -> ZonedDateTime {
        self.env.uses_clock = true;
        self.ctx.now.clone()
    }

    pub fn expr(&mut self) -> Res {
        let first = self.term()?;
        let mut v = self.sum_tail(first)?;
        while self.eat_word(&["in", "to", "as", "into"]) {
            v = self.convert(v)?;
            v = self.sum_tail(v)?;
        }
        Ok(v)
    }

    fn sum_tail(&mut self, mut v: Value) -> Res {
        loop {
            let sign = if self.eat_op('+') || self.eat_word(&["plus"]) {
                1.0
            } else if self.eat_op('-') || self.eat_word(&["minus"]) {
                -1.0
            } else {
                return Ok(v);
            };
            let rhs = self.term()?;
            v = v.add(rhs, sign)?;
            // "today + 1 month 3 days" applies each part to the calendar in turn.
            while matches!(v, Value::Date(_) | Value::Time(_)) && matches!(self.at(0), Some(Tok::Num(_))) {
                let rhs = self.term()?;
                v = v.add(rhs, sign)?;
            }
        }
    }

    /// `%` is modulo only when an operand follows it directly.
    fn percent_is_modulo(&self) -> bool {
        match self.at(1) {
            Some(Tok::Num(_) | Tok::LParen | Tok::Currency(_)) => true,
            Some(Tok::Ident(w)) => self.env.vars.contains_key(w) || !KEYWORDS.contains(&w.as_str()),
            _ => false,
        }
    }

    fn term(&mut self) -> Res {
        let mut v = self.unary()?;
        loop {
            if self.eat_op('*') || self.eat_word(&["times"]) {
                v = v.mul(self.unary()?)?;
            } else if self.eat_op('/') || self.eat_word(&["per"]) {
                v = v.div(self.unary()?)?;
            } else if self.is_word(0, &["divided"]) && self.word_at(1) == Some("by") {
                self.pos += 2;
                v = v.div(self.unary()?)?;
            } else if self.eat_op('%') || self.eat_word(&["mod"]) {
                v = v.rem(self.unary()?)?;
            } else if self.eat_word(&["of"]) {
                v = v.mul(self.unary()?)?;
            } else if matches!(v, Value::Percent(_)) && self.is_word(0, &["on", "off"]) {
                let sign = if self.eat_word(&["on"]) { 1.0 } else { -1.0 };
                self.eat_word(&["off"]);
                v = self.unary()?.add(v, sign)?;
            } else if self.eat_word(&["from", "after"]) {
                v = self.unary()?.add(v, 1.0)?;
            } else if self.eat_word(&["before"]) {
                v = self.unary()?.add(v, -1.0)?;
            } else if self.eat_word(&["ago"]) {
                let whole_days = matches!(&v, Value::Qty(_, u) if u.single().is_some_and(|a| a.word));
                let start = if whole_days { Value::Date(self.today()) } else { Value::Time(self.now()) };
                v = start.add(v, -1.0)?;
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Res {
        self.depth += 1;
        if self.depth > 100 {
            return Err("too deeply nested".into());
        }
        let v = if self.eat_op('-') {
            self.unary()?.neg()
        } else if self.eat_op('+') {
            self.unary()
        } else {
            self.power()
        };
        self.depth -= 1;
        v
    }

    fn power(&mut self) -> Res {
        let base = self.atom()?;
        let mut v = if self.eat_op('^') { base.pow(self.unary()?)? } else { base };
        if self.at(0) == Some(&Tok::Op('%')) && !self.percent_is_modulo() {
            self.pos += 1;
            v = Value::Percent(v.number()?);
        }
        Ok(v)
    }

    fn atom(&mut self) -> Res {
        let Some(tok) = self.at(0).cloned() else { return Err("unexpected end".into()) };
        self.pos += 1;
        match tok {
            Tok::Num(n) => self.after_number(n),
            Tok::Currency(code) => {
                let negative = self.eat_op('-');
                let Some(Tok::Num(n)) = self.at(0).cloned() else {
                    return Err(format!("expected an amount in {code}"));
                };
                self.pos += 1;
                let n = if negative { -n } else { n };
                Ok(Value::Qty(n, Unit::of(self.ctx.units.currency(code))))
            }
            Tok::Date(y, m, d) => Date::new(y, m, d).map(Value::Date).map_err(|_| "no such date".into()),
            Tok::Clock(h, m, s) => {
                let hour = self.meridiem(h).unwrap_or(Ok(h))?;
                self.clock(hour, m, s)
            }
            Tok::LParen => {
                let v = self.expr()?;
                if self.at(0) != Some(&Tok::RParen) {
                    return Err("missing ')'".into());
                }
                self.pos += 1;
                match v {
                    Value::Num(n) => self.with_unit(n),
                    v => Ok(v),
                }
            }
            Tok::Ident(name) => self.name(&name),
            Tok::Op(c) => Err(format!("unexpected '{c}'")),
            Tok::RParen => Err("unexpected ')'".into()),
            Tok::Comma => Err("unexpected ','".into()),
            Tok::Eq => Err("unexpected '='".into()),
        }
    }

    /// Reads am/pm and returns the hour on a 24-hour clock.
    fn meridiem(&mut self, hour: i8) -> Option<Result<i8, String>> {
        let word = self.word_at(0)?.to_lowercase();
        if word != "am" && word != "pm" {
            return None;
        }
        self.pos += 1;
        if !(1..=12).contains(&hour) {
            return Some(Err("no such time".into()));
        }
        Some(Ok(hour % 12 + if word == "pm" { 12 } else { 0 }))
    }

    /// A time today, in the place named right after it or in the local zone.
    fn clock(&mut self, h: i8, m: i8, s: i8) -> Res {
        if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&s) {
            return Err("no such time".into());
        }
        let now = self.now();
        let zone = if self.word_at(0).is_some_and(|w| !KEYWORDS.contains(&w)) { self.place() } else { None };
        let now = zone.map_or(now.clone(), |z| now.with_time_zone(z));
        let at = now.date().to_datetime(time(h, m, s, 0)).to_zoned_datetime(now.time_zone().clone());
        at.map(Value::Time).map_err(|e| e.to_string())
    }

    /// Longest run of words that names a city, country or zone.
    fn place(&mut self) -> Option<TimeZone> {
        let mut words: Vec<String> = Vec::new();
        let mut ends = Vec::new();
        let mut i = 0;
        while let (Some(w), true) = (self.word_at(i), words.len() < 6) {
            words.push(w.to_string());
            i += 1;
            ends.push(i);
            if matches!(self.at(i), Some(Tok::Op('-' | '/'))) && self.word_at(i + 1).is_some() {
                i += 1;
            }
        }
        for n in (1..=words.len()).rev() {
            // "Europe/Paris" works too: the last part is a city.
            let found = places::find(&words[..n].join(" ")).or_else(|| {
                let iana = format!("{}/{}", words[0], words[1..n].join("_"));
                TimeZone::get(&iana).ok()
            });
            if let Some(zone) = found {
                self.pos += ends[n - 1];
                return Some(zone);
            }
        }
        None
    }

    fn after_number(&mut self, n: f64) -> Res {
        if n.fract() == 0.0 && (1.0..=31.0).contains(&n) {
            if let Some(hour) = self.meridiem(n as i8) {
                return self.clock(hour?, 0, 0);
            }
            // 25 December 2026
            let free = |w: &&str| !self.env.vars.contains_key(*w);
            if let Some(m) = self.word_at(0).filter(free).and_then(month) {
                self.pos += 1;
                return self.date_with_year(m, n as i8);
            }
        }
        let mut v = self.with_unit(n)?;
        // 5 ft 3 in, 1 h 30 min
        while let (Value::Qty(_, u), Some(Tok::Num(next))) = (&v, self.at(0).cloned()) {
            let calendar = u.single().is_some_and(|a| a.word && a.symbol != "day" && a.symbol != "week");
            if calendar {
                break;
            }
            self.pos += 1;
            let part = self.with_unit(next)?;
            if !matches!(part, Value::Qty(..)) {
                return Err("missing operator".into());
            }
            v = v.add(part, 1.0)?;
        }
        Ok(v)
    }

    fn date_with_year(&mut self, m: i8, d: i8) -> Res {
        let comma = usize::from(self.at(0) == Some(&Tok::Comma));
        let year = match self.at(comma) {
            Some(Tok::Num(y)) if y.fract() == 0.0 && (1000.0..=9999.0).contains(y) => Some(*y as i16),
            _ => None,
        };
        let year = match year {
            Some(y) => {
                self.pos += comma + 1;
                y
            }
            None => self.today().year(),
        };
        Date::new(year, m, d).map(Value::Date).map_err(|_| "no such date".into())
    }

    fn with_unit(&mut self, n: f64) -> Res {
        if let Some(Tok::Currency(code)) = self.at(0) {
            let atom = self.ctx.units.currency(code);
            self.pos += 1;
            return Ok(Value::Qty(n, Unit::of(atom)));
        }
        let Some(unit) = self.unit(false)? else { return Ok(Value::Num(n)) };
        if unit.dim() == super::units::NONE {
            return Ok(Value::Num(n * unit.ratio(&Unit::default())?));
        }
        Ok(Value::Qty(n, unit))
    }

    /// One unit name with an optional power: `m`, `m^2`.
    fn unit_atom(&mut self, target: bool) -> Option<Unit> {
        let name = self.word_at(0)?;
        if name == "in" && !target {
            // "5 in" is inches unless something to convert to follows.
            let converts = matches!(self.at(1), Some(Tok::Ident(w)) if !matches!(w.as_str(), "in" | "to" | "as" | "into"));
            if converts || matches!(self.at(1), Some(Tok::Currency(_) | Tok::Op('%'))) {
                return None;
            }
        } else if KEYWORDS.contains(&name) && name != "in" {
            return None;
        }
        let atom = self.ctx.units.get(name)?;
        self.pos += 1;
        if self.at(0) == Some(&Tok::Op('^')) {
            if let Some(Tok::Num(p)) = self.at(1) {
                if p.fract() == 0.0 && (1.0..=9.0).contains(p) {
                    let p = *p as i32;
                    self.pos += 2;
                    return Some(Unit::of(atom).pow(p));
                }
            }
        }
        Some(Unit::of(atom))
    }

    /// A unit such as `km`, `m^2` or `km/h`.
    fn unit(&mut self, target: bool) -> Result<Option<Unit>, String> {
        let currency = match self.at(0) {
            Some(Tok::Currency(code)) if target => Some(*code),
            _ => None,
        };
        let first = if let Some(code) = currency {
            self.pos += 1;
            Some(Unit::of(self.ctx.units.currency(code)))
        } else {
            self.unit_atom(target)
        };
        let Some(mut unit) = first else { return Ok(None) };
        loop {
            let divides = self.at(0) == Some(&Tok::Op('/')) || self.is_word(0, &["per"]);
            let next_is_unit = self.word_at(1).is_some_and(|w| target || !self.env.vars.contains_key(w));
            if !divides || !next_is_unit {
                return Ok(Some(unit));
            }
            self.pos += 1;
            match self.unit_atom(true) {
                Some(next) => unit.0.extend(next.pow(-1).0),
                None => {
                    self.pos -= 1;
                    return Ok(Some(unit));
                }
            }
        }
    }

    fn convert(&mut self, v: Value) -> Res {
        if self.eat_op('%') {
            let share = |a: Value, b: Value| a.div(b)?.number();
            if self.eat_word(&["of"]) {
                return Ok(Value::Percent(share(v, self.unary()?)? * 100.0));
            }
            if self.eat_word(&["on"]) {
                return Ok(Value::Percent((share(v, self.unary()?)? - 1.0) * 100.0));
            }
            if self.eat_word(&["off"]) {
                return Ok(Value::Percent((1.0 - share(v, self.unary()?)?) * 100.0));
            }
            return Ok(Value::Percent(if let Value::Percent(p) = v { p } else { v.number()? * 100.0 }));
        }
        let target = self.word_at(0).unwrap_or("").to_string();
        let base = match target.as_str() {
            "hex" | "hexadecimal" => Some(16),
            "bin" | "binary" => Some(2),
            "oct" | "octal" => Some(8),
            "decimal" | "number" => Some(10),
            _ => None,
        };
        if let Some(base) = base {
            self.pos += 1;
            let n = v.number()?;
            return Ok(if base == 10 { Value::Num(n) } else { Value::Based(n, base) });
        }
        if let Value::Time(t) = &v {
            let zone = self.place().ok_or(format!("unknown place '{target}'"))?;
            return Ok(Value::Time(t.with_time_zone(zone)));
        }
        match self.unit(true)? {
            Some(unit) => v.convert(&unit),
            None if target.is_empty() => Err("convert to what?".into()),
            None => Err(format!("unknown unit '{target}'")),
        }
    }

    fn args(&mut self) -> Result<Vec<Value>, String> {
        self.pos += 1;
        let mut args = Vec::new();
        if self.at(0) == Some(&Tok::RParen) {
            self.pos += 1;
            return Ok(args);
        }
        loop {
            args.push(self.expr()?);
            self.pos += 1;
            match self.toks.get(self.pos - 1).map(|t| &t.tok) {
                Some(Tok::Comma) => {}
                Some(Tok::RParen) => return Ok(args),
                _ => return Err("missing ')'".into()),
            }
        }
    }

    fn name(&mut self, name: &str) -> Res {
        if self.at(0) == Some(&Tok::LParen) && !self.env.vars.contains_key(name) {
            let args = self.args()?;
            if let Some(r) = functions::call(name, &args) {
                return r;
            }
            let nums = args.iter().map(Value::number).collect::<Result<Vec<_>, _>>()?;
            return match &self.ctx.plugins {
                Some(p) if p.has(name) => p.call(name, &nums),
                _ => Err(format!("unknown function '{name}'")),
            };
        }
        if let Some(v) = self.env.vars.get(name) {
            return match v.clone() {
                // `n km` where n is a plain number
                Value::Num(n) if self.word_at(0).is_some_and(|w| !self.env.vars.contains_key(w)) => self.with_unit(n),
                v => Ok(v),
            };
        }
        if let Some(r) = self.date_word(name) {
            return r;
        }
        match name {
            "sum" | "total" | "avg" | "average" | "count" => {
                self.env.used_section = true;
                match name {
                    "sum" | "total" => functions::total(&self.env.section),
                    "count" => Ok(Value::Num(self.env.section.len() as f64)),
                    _ => functions::average(&self.env.section),
                }
            }
            "ans" => Err("no previous result".into()),
            _ => self.unit_or_error(name),
        }
    }

    /// A unit on its own counts as one of it, except in "days until ...".
    fn unit_or_error(&mut self, name: &str) -> Res {
        self.pos -= 1;
        let Some(unit) = self.unit(true)? else {
            self.pos += 1;
            return Err(format!("unknown '{name}'"));
        };
        if unit.dim() != TIME {
            return Ok(Value::Qty(1.0, unit));
        }
        let (from, to) = if self.eat_word(&["until", "till"]) {
            let start = self.pos;
            let mut end = self.unary()?;
            let today = self.today();
            // A date without a year means the next one.
            let has_year = self.toks[start..self.pos].iter().any(|t| matches!(t.tok, Tok::Num(n) if n >= 1000.0));
            if let Value::Date(d) = &end {
                if *d < today && !has_year && self.toks[start..self.pos].iter().any(|t| matches!(t.tok, Tok::Num(_))) {
                    end = Value::Date(date(d.year() + 1, d.month(), 1).with().day(d.day()).build().unwrap_or(*d));
                }
            }
            (self.reference(&end), end)
        } else if self.eat_word(&["since"]) {
            let start = self.unary()?;
            (start.clone(), self.reference(&start))
        } else if self.eat_word(&["between"]) {
            let a = self.unary()?;
            if !self.eat_word(&["and"]) {
                return Err("expected 'and'".into());
            }
            (a, self.unary()?)
        } else {
            return Ok(Value::Qty(1.0, unit));
        };
        if !matches!((&from, &to), (Value::Date(_) | Value::Time(_), Value::Date(_) | Value::Time(_))) {
            return Err("expected a date".into());
        }
        to.add(from, -1.0)?.convert(&unit)
    }

    /// "Now", as precise as the value it is compared with.
    fn reference(&mut self, other: &Value) -> Value {
        match other {
            Value::Date(_) => Value::Date(self.today()),
            _ => Value::Time(self.now()),
        }
    }

    fn date_word(&mut self, word: &str) -> Option<Res> {
        let lower = word.to_lowercase();
        let day = |p: &mut Self, n: i64| {
            let d = p.today().checked_add(jiff::Span::new().days(n));
            Some(d.map(Value::Date).map_err(|e| e.to_string()))
        };
        match lower.as_str() {
            "today" => return day(self, 0),
            "tomorrow" => return day(self, 1),
            "yesterday" => return day(self, -1),
            "now" | "time" => return Some(Ok(Value::Time(self.now()))),
            "next" | "last" => {
                let sign = if lower == "next" { 1 } else { -1 };
                let what = self.word_at(0)?.to_lowercase();
                self.pos += 1;
                if let Some((_, w)) = DAYS.iter().find(|d| d.0 == what) {
                    let d = self.today().nth_weekday(sign, *w);
                    return Some(d.map(Value::Date).map_err(|e| e.to_string()));
                }
                let unit = self.ctx.units.get(&what).filter(|a| a.word && a.dim == TIME);
                return Some(match unit {
                    Some(a) => Value::Date(self.today()).add(Value::Qty(f64::from(sign), Unit::of(a)), 1.0),
                    None => Err(format!("unknown date '{word} {what}'")),
                });
            }
            _ => {}
        }
        if let Some((_, w)) = DAYS.iter().find(|d| d.0 == lower) {
            let d = self.today().nth_weekday(1, *w);
            return Some(d.map(Value::Date).map_err(|e| e.to_string()));
        }
        // December 25, 2026
        let m = month(word)?;
        match self.at(0) {
            Some(Tok::Num(d)) if d.fract() == 0.0 && (1.0..=31.0).contains(d) => {
                let d = *d as i8;
                self.pos += 1;
                Some(self.date_with_year(m, d))
            }
            _ => None,
        }
    }
}
