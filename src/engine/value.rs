//! The kinds of result a line can have, and arithmetic between them.

use super::units::{Unit, NONE, TIME};
use jiff::{civil::Date, Span, Unit as TimeUnit, ZonedDateTime};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    /// A number shown in base 2, 8 or 16.
    Based(f64, u32),
    /// Stored as written: 5% is 5.0.
    Percent(f64),
    Qty(f64, Unit),
    Date(Date),
    Time(ZonedDateTime),
    Text(String),
}

use Value::*;

pub type Res = Result<Value, String>;

/// Collapses a unitless quantity into a number.
fn qty(v: f64, u: Unit) -> Value {
    if u.0.is_empty() {
        Num(v)
    } else {
        Qty(v, u)
    }
}

impl Value {
    pub fn kind(&self) -> &'static str {
        match self {
            Num(_) | Based(..) => "a number",
            Percent(_) => "a percentage",
            Qty(..) => "a quantity",
            Date(_) => "a date",
            Time(_) => "a time",
            Text(_) => "text",
        }
    }

    /// The plain number behind this value, for functions that ignore units.
    pub fn number(&self) -> Result<f64, String> {
        match self {
            Num(n) | Based(n, _) | Qty(n, _) => Ok(*n),
            Percent(p) => Ok(p / 100.0),
            other => Err(format!("expected a number, got {}", other.kind())),
        }
    }

    pub fn neg(self) -> Res {
        self.map(|n| -n)
    }

    /// Applies `f` to the amount and keeps the unit.
    pub fn map(self, f: impl Fn(f64) -> f64) -> Res {
        Ok(match self {
            Num(n) => Num(f(n)),
            Based(n, b) => Based(f(n), b),
            Percent(n) => Percent(f(n)),
            Qty(n, u) => Qty(f(n), u),
            other => return Err(format!("expected a number, got {}", other.kind())),
        })
    }

    pub fn add(self, rhs: Value, sign: f64) -> Res {
        Ok(match (self, rhs) {
            (Based(a, base), Num(b) | Based(b, _)) => Based(a + sign * b, base),
            (Num(a), Num(b) | Based(b, _)) => Num(a + sign * b),
            (Percent(a), Percent(b)) => Percent(a + sign * b),
            (a, Percent(p)) if !matches!(a, Date(_) | Time(_) | Text(_)) => a.map(|n| n * (1.0 + sign * p / 100.0))?,
            (Percent(p), b) if !matches!(b, Date(_) | Time(_) | Text(_)) => Num(p / 100.0).add(b, sign)?,
            // A bare number takes on the unit of the other side.
            (Qty(a, u), Num(b) | Based(b, _)) => Qty(a + sign * b, u),
            (Num(a) | Based(a, _), Qty(b, u)) => Qty(a + sign * b, u),
            (Qty(a, u), Qty(b, v)) => Qty(a + sign * b * v.ratio(&u)?, u),
            (Date(d), Qty(n, u)) if u.dim() == TIME => shift_date(d, sign * n, &u)?,
            (Time(t), Qty(n, u)) if u.dim() == TIME => Time(shift_time(&t, sign * n, &u)?),
            (Qty(n, u), d @ (Date(_) | Time(_))) if sign > 0.0 => d.add(Qty(n, u), 1.0)?,
            (Date(a), Date(b)) if sign < 0.0 => {
                let days = b.until(a).map_err(|e| e.to_string())?.get_days();
                Qty(days.into(), super::units::Units::default().get("day").map(Unit::of).unwrap_or_default())
            }
            (a @ (Date(_) | Time(_)), b @ (Date(_) | Time(_))) if sign < 0.0 => {
                let (a, b) = (a.to_time()?, b.to_time()?);
                let hours = a.duration_since(&b).as_secs_f64() / 3600.0;
                Qty(hours, super::units::Units::default().get("h").map(Unit::of).unwrap_or_default())
            }
            (a, b) => {
                let verb = if sign > 0.0 { "add" } else { "subtract" };
                return Err(format!("can't {verb} {} and {}", a.kind(), b.kind()));
            }
        })
    }

    pub fn to_time(&self) -> Result<ZonedDateTime, String> {
        match self {
            Time(t) => Ok(t.clone()),
            Date(d) => d.to_zoned_datetime(jiff::tz::TimeZone::system()).map_err(|e| e.to_string()),
            other => Err(format!("expected a date, got {}", other.kind())),
        }
    }

    pub fn mul(self, rhs: Value) -> Res {
        Ok(match (self, rhs) {
            (Percent(a), Percent(b)) => Percent(a * b / 100.0),
            (Qty(a, u), Qty(b, v)) => {
                let (unit, k) = u.combine(&v, 1)?;
                qty(a * b * k, unit)
            }
            (Qty(a, u), b) | (b, Qty(a, u)) => Qty(a * b.number()?, u),
            (Based(a, base), b) => Based(a * b.number()?, base),
            (a, b) => Num(a.number()? * b.number()?),
        })
    }

    pub fn div(self, rhs: Value) -> Res {
        if rhs.number()? == 0.0 {
            return Err("divide by zero".into());
        }
        Ok(match (self, rhs) {
            (Qty(a, u), Qty(b, v)) => {
                let (unit, k) = u.combine(&v, -1)?;
                qty(a / b * k, unit)
            }
            (Qty(a, u), b) => Qty(a / b.number()?, u),
            (a, Qty(b, v)) => Qty(a.number()? / b, v.pow(-1)),
            (Percent(a), Percent(b)) => Num(a / b),
            (Percent(a), b) => Percent(a / b.number()?),
            (Based(a, base), b) => Based(a / b.number()?, base),
            (a, b) => Num(a.number()? / b.number()?),
        })
    }

    pub fn rem(self, rhs: Value) -> Res {
        if let (Qty(a, u), Qty(b, v)) = (&self, &rhs) {
            return Ok(Qty(a % (b * v.ratio(u)?), u.clone()));
        }
        let b = rhs.number()?;
        if b == 0.0 {
            return Err("divide by zero".into());
        }
        self.map(|a| a % b)
    }

    pub fn pow(self, rhs: Value) -> Res {
        let n = rhs.number()?;
        match self {
            Qty(a, u) => {
                if n.fract() != 0.0 || n.abs() > 9.0 {
                    return Err("units need a small whole-number power".into());
                }
                Ok(qty(a.powf(n), if n == 0.0 { Unit::default() } else { u.pow(n as i32) }))
            }
            Based(a, base) => Ok(Based(a.powf(n), base)),
            a => Ok(Num(a.number()?.powf(n))),
        }
    }

    pub fn convert(self, to: &Unit) -> Res {
        match self {
            Qty(v, u) => Ok(Qty(u.convert(v, to)?, to.clone())),
            Num(v) | Based(v, _) => Ok(if to.dim() == NONE { Num(v / to.ratio(&Unit::default())?) } else { Qty(v, to.clone()) }),
            other => Err(format!("can't convert {} to {}", other.kind(), to.symbol(true))),
        }
    }
}

/// Whole days, weeks, months and years follow the calendar; everything else is exact seconds.
fn calendar_span(n: f64, u: &Unit) -> Option<Span> {
    if n.fract() != 0.0 || n.abs() > 1e6 {
        return None;
    }
    let n = n as i64;
    let span = Span::new();
    match u.single()?.symbol.as_str() {
        "day" => span.try_days(n),
        "week" => span.try_weeks(n),
        "fortnight" => span.try_weeks(n * 2),
        "month" => span.try_months(n),
        "quarter" => span.try_months(n * 3),
        "year" => span.try_years(n),
        "decade" => span.try_years(n * 10),
        "century" => span.try_years(n * 100),
        _ => return None,
    }
    .ok()
}

fn shift_date(d: Date, n: f64, u: &Unit) -> Res {
    if let Some(span) = calendar_span(n, u) {
        return d.checked_add(span).map(Date).map_err(|_| "date out of range".into());
    }
    Ok(Time(shift_time(&Date(d).to_time()?, n, u)?))
}

fn shift_time(t: &ZonedDateTime, n: f64, u: &Unit) -> Result<ZonedDateTime, String> {
    let span = match calendar_span(n, u) {
        Some(span) => span,
        None => {
            let seconds = (n * u.0.iter().map(|(a, p)| a.scale.powi(*p)).product::<f64>()).round();
            Span::new().try_seconds(seconds as i64).map_err(|_| "time out of range")?
        }
    };
    let moved = t.checked_add(span).map_err(|_| "time out of range".to_string())?;
    moved.round(TimeUnit::Second).map_err(|e| e.to_string())
}
