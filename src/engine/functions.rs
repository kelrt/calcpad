//! Built-in functions.

use super::units::{Unit, ANGLE};
use super::value::{Res, Value};

pub const NAMES: &[&str] = &[
    "sqrt", "cbrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "exp", "ln",
    "log", "log2", "round", "floor", "ceil", "trunc", "sign", "min", "max", "sum", "avg", "mean", "median", "stdev",
    "count", "pow", "mod", "hypot", "gcd", "lcm", "fact",
];

/// Sum of values that may carry different but compatible units.
pub fn total(values: &[Value]) -> Res {
    let mut it = values.iter().cloned();
    let first = it.next().ok_or("nothing to add up")?;
    it.try_fold(first, |a, b| a.add(b, 1.0))
}

pub fn average(values: &[Value]) -> Res {
    total(values)?.map(|n| n / values.len() as f64)
}

/// The values as numbers in the first quantity's unit, plus that unit.
fn aligned(a: &[Value]) -> Result<(Vec<f64>, Option<Unit>), String> {
    let unit = a.iter().find_map(|v| match v {
        Value::Qty(_, u) => Some(u.clone()),
        _ => None,
    });
    let nums = a.iter().map(|v| match (v, &unit) {
        (Value::Qty(n, u), Some(to)) => u.convert(*n, to),
        _ => v.number(),
    });
    Ok((nums.collect::<Result<_, _>>()?, unit))
}

fn gcd(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        a.abs()
    } else {
        gcd(b, a % b)
    }
}

/// Returns None when there is no built-in with this name.
pub fn call(name: &str, a: &[Value]) -> Option<Res> {
    NAMES.contains(&name).then(|| run(name, a))
}

fn run(name: &str, a: &[Value]) -> Res {
    let need = |n: usize| match a.len() == n {
        true => Ok(()),
        false => Err(format!("{name}() takes {n} argument(s)")),
    };
    let num = |i: usize| a[i].number();
    // Trigonometry reads angles in radians unless they carry a unit.
    let angle = || match &a[0] {
        Value::Qty(n, u) if u.dim() == ANGLE && u.single().is_some() => Ok(n * u.0[0].0.scale),
        v => v.number(),
    };
    let plain = |f: fn(f64) -> f64| -> Res {
        need(1)?;
        let y = f(num(0)?);
        if y.is_nan() {
            return Err(format!("{name}() is undefined here"));
        }
        Ok(Value::Num(y))
    };
    let keep = |f: fn(f64) -> f64| -> Res {
        need(1)?;
        a[0].clone().map(f)
    };
    let pick = |f: fn(f64, f64) -> f64| -> Res {
        let (nums, unit) = aligned(a)?;
        let n = nums.into_iter().reduce(f).ok_or(format!("{name}() needs arguments"))?;
        Ok(unit.map_or(Value::Num(n), |u| Value::Qty(n, u)))
    };
    match name {
        "sqrt" | "cbrt" => {
            need(1)?;
            let root = if name == "sqrt" { 2 } else { 3 };
            match &a[0] {
                Value::Qty(n, u) if u.0.iter().all(|x| x.1 % root == 0) => {
                    let unit = Unit(u.0.iter().map(|(a, p)| (a.clone(), p / root)).collect());
                    Ok(Value::Qty(if root == 2 { n.sqrt() } else { n.cbrt() }, unit))
                }
                Value::Qty(..) => Err(format!("can't take {name} of this unit")),
                _ if name == "sqrt" => plain(f64::sqrt),
                _ => plain(f64::cbrt),
            }
        }
        "sin" | "cos" | "tan" => {
            need(1)?;
            let x = angle()?;
            Ok(Value::Num(match name {
                "sin" => x.sin(),
                "cos" => x.cos(),
                _ => x.tan(),
            }))
        }
        "asin" => plain(f64::asin),
        "acos" => plain(f64::acos),
        "atan" => plain(f64::atan),
        "sinh" => plain(f64::sinh),
        "cosh" => plain(f64::cosh),
        "tanh" => plain(f64::tanh),
        "exp" => plain(f64::exp),
        "ln" => plain(f64::ln),
        "log2" => plain(f64::log2),
        "log" if a.len() == 2 => Ok(Value::Num(num(0)?.log(num(1)?))),
        "log" => plain(f64::log10),
        "abs" => keep(f64::abs),
        "floor" => keep(f64::floor),
        "ceil" => keep(f64::ceil),
        "trunc" => keep(f64::trunc),
        "round" if a.len() == 2 => {
            let k = 10f64.powf(num(1)?.trunc());
            a[0].clone().map(|n| (n * k).round() / k)
        }
        "round" => keep(f64::round),
        "sign" => plain(|n| if n == 0.0 { 0.0 } else { n.signum() }),
        "min" => pick(f64::min),
        "max" => pick(f64::max),
        "sum" if a.is_empty() => Ok(Value::Num(0.0)),
        "sum" => total(a),
        "avg" | "mean" => average(a),
        "count" => Ok(Value::Num(a.len() as f64)),
        "median" | "stdev" => {
            let (mut n, unit) = aligned(a)?;
            let len = n.len();
            if len == 0 || (name == "stdev" && len < 2) {
                return Err(format!("{name}() needs more arguments"));
            }
            let r = if name == "median" {
                n.sort_by(f64::total_cmp);
                (n[(len - 1) / 2] + n[len / 2]) / 2.0
            } else {
                let mean = n.iter().sum::<f64>() / len as f64;
                (n.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (len - 1) as f64).sqrt()
            };
            Ok(unit.map_or(Value::Num(r), |u| Value::Qty(r, u)))
        }
        "fact" => {
            need(1)?;
            let n = num(0)?;
            if n < 0.0 || n.fract() != 0.0 || n > 170.0 {
                return Err("fact() needs a whole number from 0 to 170".into());
            }
            Ok(Value::Num((1..=n as u32).map(f64::from).product()))
        }
        _ => {
            need(2)?;
            if name == "pow" {
                return a[0].clone().pow(a[1].clone());
            }
            if name == "mod" {
                return a[0].clone().rem(a[1].clone());
            }
            let (x, y) = (num(0)?, num(1)?);
            Ok(Value::Num(match name {
                "atan2" => x.atan2(y),
                "hypot" => x.hypot(y),
                _ if x.fract() != 0.0 || y.fract() != 0.0 => return Err(format!("{name}() needs whole numbers")),
                "gcd" => gcd(x, y),
                _ if x == 0.0 || y == 0.0 => 0.0,
                _ => (x * y).abs() / gcd(x, y),
            }))
        }
    }
}
