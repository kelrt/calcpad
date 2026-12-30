//! The calculator: text in, one result per line out. Knows nothing about the user interface.

pub mod format;
pub mod functions;
pub mod lexer;
pub mod parser;
pub mod places;
pub mod units;
pub mod value;

use crate::plugins::Plugins;
use jiff::ZonedDateTime;
use lexer::Tok;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use units::{Atom, Units};
use value::{Res, Value};

/// Everything outside the sheet that results depend on.
pub struct Context {
    pub now: ZonedDateTime,
    pub units: Units,
    pub plugins: Option<Rc<Plugins>>,
}

impl Context {
    pub fn new(now: ZonedDateTime) -> Self {
        Context { now, units: Units::default(), plugins: None }
    }

    /// Defines units such as `sprint = "2 weeks"`. Returns a message for each one that fails.
    pub fn set_custom_units(&mut self, defs: &BTreeMap<String, String>) -> Vec<String> {
        self.units.custom.clear();
        let mut pending: Vec<_> = defs.iter().collect();
        // Units may build on each other in any order, so retry until nothing changes.
        loop {
            let mut errors = Vec::new();
            let before = pending.len();
            pending.retain(|(name, def)| match self.custom_unit(name, def) {
                Ok(atom) => {
                    self.units.custom.insert(name.to_string(), Arc::new(atom));
                    false
                }
                Err(e) => {
                    errors.push(format!("unit '{name}': {e}"));
                    true
                }
            });
            if pending.is_empty() || pending.len() == before {
                return errors;
            }
        }
    }

    fn custom_unit(&self, name: &str, def: &str) -> Result<Atom, String> {
        let (toks, _) = lexer::tokenize(name);
        if !matches!(&toks[..], [t] if matches!(t.tok, Tok::Ident(_)) && t.span == (0..name.len())) {
            return Err("the name must be a single word".into());
        }
        let result = Document::evaluate(def, self).lines.into_iter().next().and_then(|l| l.result);
        let (n, dim, base) = match result.unwrap_or(Err("empty definition".into()))? {
            Value::Num(n) => (n, units::NONE, 1.0),
            Value::Qty(n, u) => (n, u.dim(), u.0.iter().map(|(a, p)| a.scale.powi(*p)).product()),
            other => return Err(format!("can't be defined as {}", other.kind())),
        };
        if n <= 0.0 || !n.is_finite() {
            return Err("must be a positive amount".into());
        }
        Ok(Atom { symbol: name.into(), dim, scale: n * base, offset: 0.0, word: false })
    }
}

/// State carried from line to line.
#[derive(Default)]
pub struct Env {
    pub vars: HashMap<String, Value>,
    /// Results since the last heading, for `sum` and `avg`.
    pub section: Vec<Value>,
    pub used_section: bool,
    pub uses_clock: bool,
}

pub struct LineResult {
    /// None for blank lines, headings and comments.
    pub result: Option<Res>,
}

pub struct Document {
    pub lines: Vec<LineResult>,
    pub vars: HashMap<String, Value>,
    /// True when results change as time passes.
    pub uses_clock: bool,
}

impl Document {
    pub fn evaluate(text: &str, ctx: &Context) -> Document {
        let mut env = Env::default();
        env.vars.insert("pi".into(), Value::Num(std::f64::consts::PI));
        env.vars.insert("e".into(), Value::Num(std::f64::consts::E));
        let lines = text.split('\n').map(|l| LineResult { result: eval_line(l, &mut env, ctx) }).collect();
        Document { lines, vars: env.vars, uses_clock: env.uses_clock }
    }
}

fn eval_line(line: &str, env: &mut Env, ctx: &Context) -> Option<Res> {
    if line.trim_start().starts_with('#') {
        env.section.clear();
        return None;
    }
    let code = &line[..lexer::comment_start(line).unwrap_or(line.len())];
    let code = &code[lexer::label_len(code)..];
    if code.trim().is_empty() {
        return None;
    }
    let (toks, error) = lexer::tokenize(code);
    if let Some(e) = error {
        return Some(Err(e));
    }
    let (target, body) = match &toks[..] {
        [a, b, rest @ ..] if b.tok == Tok::Eq => match &a.tok {
            Tok::Ident(name) => (Some(name.clone()), rest),
            _ => (None, &toks[..]),
        },
        _ => (None, &toks[..]),
    };
    env.used_section = false;
    let mut p = parser::Parser { toks: body, pos: 0, env, ctx, depth: 0 };
    let result = p.expr().and_then(|v| match body.get(p.pos) {
        Some(t) => Err(format!("unexpected '{}'", &code[t.span.clone()])),
        None => Ok(v),
    });
    if let Ok(v) = &result {
        let summable = matches!(v, Value::Num(_) | Value::Based(..) | Value::Qty(..));
        if summable && !env.used_section {
            env.section.push(v.clone());
        }
        env.vars.insert("ans".into(), v.clone());
        if let Some(name) = target {
            env.vars.insert(name, v.clone());
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests;
