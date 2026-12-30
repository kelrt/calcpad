//! Turns values into the text shown in the results column.

use super::value::Value;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separators {
    /// 1,234.5
    Comma,
    /// 1 234.5
    Space,
    /// 1.234,5
    Dot,
    /// 1234.5
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NumberFormat {
    pub precision: usize,
    pub separators: Separators,
    pub clock_24h: bool,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat { precision: 6, separators: Separators::Comma, clock_24h: true }
    }
}

impl NumberFormat {
    fn group(&self, plain: &str) -> String {
        let (sep, point) = match self.separators {
            Separators::Comma => (",", "."),
            Separators::Space => (" ", "."),
            Separators::Dot => (".", ","),
            Separators::None => ("", "."),
        };
        let (sign, digits) = plain.strip_prefix('-').map_or(("", plain), |d| ("-", d));
        let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
        let mut out = String::from(sign);
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                out.push_str(sep);
            }
            out.push(c);
        }
        if !frac.is_empty() {
            out.push_str(point);
            out.push_str(frac);
        }
        out
    }

    pub fn number(&self, v: f64) -> String {
        if v.is_nan() {
            return "NaN".into();
        }
        if v.is_infinite() {
            return if v > 0.0 { "∞" } else { "-∞" }.into();
        }
        let precision = self.precision.min(15);
        if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 0.5 * 10f64.powi(-(precision as i32))) {
            let s = format!("{v:.precision$e}");
            let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
            return format!("{}e{exp}", trim(mantissa));
        }
        let s = format!("{v:.precision$}");
        let s = trim(&s);
        self.group(if s == "-0" { "0" } else { s })
    }

    fn money(&self, v: f64, code: &str) -> String {
        // Tiny amounts (mostly crypto) need more than cents.
        let decimals = if v != 0.0 && v.abs() < 0.1 { 8 } else { 2 };
        let s = format!("{:.decimals$}", v.abs());
        let s = if decimals == 8 { trim(&s) } else { &s };
        let sign = if v < 0.0 && s.contains(|c: char| ('1'..='9').contains(&c)) { "-" } else { "" };
        let amount = self.group(s);
        match code {
            "USD" => format!("{sign}${amount}"),
            "EUR" => format!("{sign}€{amount}"),
            "GBP" => format!("{sign}£{amount}"),
            _ => format!("{sign}{amount} {code}"),
        }
    }

    pub fn value(&self, v: &Value) -> String {
        match v {
            Value::Num(n) => self.number(*n),
            Value::Based(n, base) => based(*n, *base).unwrap_or_else(|| self.number(*n)),
            Value::Percent(p) => format!("{}%", self.number(*p)),
            Value::Qty(n, unit) => {
                if let Some((money, 1)) = unit.0.first().filter(|(a, _)| a.dim == super::units::MONEY) {
                    let rest = super::units::Unit(unit.0[1..].to_vec()).symbol(false);
                    return format!("{}{rest}", self.money(*n, &money.symbol));
                }
                let symbol = unit.symbol(n.abs() != 1.0);
                let gap = if symbol.starts_with('°') { "" } else { " " };
                format!("{}{gap}{symbol}", self.number(*n))
            }
            Value::Date(d) => d.strftime("%a %-d %b %Y").to_string(),
            Value::Time(t) => {
                let clock = if self.clock_24h { "%H:%M" } else { "%-I:%M %p" };
                t.strftime(&format!("%a %-d %b %Y, {clock} %Z")).to_string()
            }
            Value::Text(s) => s.clone(),
        }
    }
}

fn trim(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

fn based(v: f64, base: u32) -> Option<String> {
    if v.fract() != 0.0 || v.abs() >= 9e15 {
        return None;
    }
    let sign = if v < 0.0 { "-" } else { "" };
    let n = v.abs() as u64;
    Some(match base {
        2 => format!("{sign}0b{n:b}"),
        8 => format!("{sign}0o{n:o}"),
        _ => format!("{sign}0x{n:X}"),
    })
}
