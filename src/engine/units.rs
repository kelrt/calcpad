//! Units of measure and currencies. A unit is a product of atoms raised to powers.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// Exponents of: length, mass, time, temperature, data, angle, money, current.
pub type Dim = [i32; 8];
pub const MONEY: Dim = [0, 0, 0, 0, 0, 0, 1, 0];
pub const TIME: Dim = [0, 0, 1, 0, 0, 0, 0, 0];
pub const ANGLE: Dim = [0, 0, 0, 0, 0, 1, 0, 0];
pub const NONE: Dim = [0; 8];

#[derive(Debug, PartialEq)]
pub struct Atom {
    pub symbol: String,
    pub dim: Dim,
    /// Size in base units. NaN for a currency whose rate is unknown.
    pub scale: f64,
    /// Zero point in base units, only used by temperatures.
    pub offset: f64,
    /// Written-out names take a plural "s".
    pub word: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Unit(pub Vec<(Arc<Atom>, i32)>);

impl Unit {
    pub fn of(atom: Arc<Atom>) -> Self {
        Unit(vec![(atom, 1)])
    }

    pub fn dim(&self) -> Dim {
        let mut d = NONE;
        for (a, p) in &self.0 {
            for (total, x) in d.iter_mut().zip(a.dim) {
                *total += x * p;
            }
        }
        d
    }

    /// The atom, when this is a plain single unit.
    pub fn single(&self) -> Option<&Arc<Atom>> {
        match &self.0[..] {
            [(a, 1)] => Some(a),
            _ => None,
        }
    }

    pub fn symbol(&self, plural: bool) -> String {
        let part = |a: &Atom, p: i32| {
            let s = if a.word && plural { "s" } else { "" };
            let pow = match p {
                1 => String::new(),
                2 => "²".into(),
                3 => "³".into(),
                n => format!("^{n}"),
            };
            format!("{}{s}{pow}", a.symbol)
        };
        let top: Vec<_> = self.0.iter().filter(|x| x.1 > 0).map(|(a, p)| part(a, *p)).collect();
        let bottom: Vec<_> = self
            .0
            .iter()
            .filter(|x| x.1 < 0)
            .map(|(a, p)| part(&Atom { symbol: a.symbol.clone(), word: false, ..**a }, -p))
            .collect();
        let top = top.join("·");
        match bottom.len() {
            0 => top,
            1 => format!("{top}/{}", bottom[0]),
            _ => format!("{top}/({})", bottom.join("·")),
        }
    }

    /// Factor that turns an amount in `self` into an amount in `to`, ignoring zero points.
    pub fn ratio(&self, to: &Unit) -> Result<f64, String> {
        if self.dim() != to.dim() {
            return Err(format!("can't convert {} to {}", self.symbol(true), to.symbol(true)));
        }
        let mut merged: Vec<(&Atom, i32)> = Vec::new();
        for (a, p) in self.0.iter().map(|(a, p)| (a, *p)).chain(to.0.iter().map(|(a, p)| (a, -p))) {
            match merged.iter_mut().find(|(m, _)| m.symbol == a.symbol) {
                Some(m) => m.1 += p,
                None => merged.push((a, p)),
            }
        }
        let mut r = 1.0;
        for (a, p) in merged.into_iter().filter(|m| m.1 != 0) {
            if a.scale.is_nan() {
                return Err(format!("no exchange rate for {}", a.symbol));
            }
            r *= a.scale.powi(p);
        }
        Ok(r)
    }

    pub fn convert(&self, v: f64, to: &Unit) -> Result<f64, String> {
        let r = self.ratio(to)?;
        Ok(match (self.single(), to.single()) {
            (Some(a), Some(b)) if a.offset != b.offset => (v * a.scale + a.offset - b.offset) / b.scale,
            _ => v * r,
        })
    }

    pub fn pow(&self, n: i32) -> Unit {
        Unit(self.0.iter().map(|(a, p)| (a.clone(), p * n)).collect())
    }

    /// Multiplies by `other` (or divides, for sign -1). Returns the unit and a correction factor.
    pub fn combine(&self, other: &Unit, sign: i32) -> Result<(Unit, f64), String> {
        let mut out = self.clone();
        let mut factor = 1.0;
        for (a, p) in &other.0 {
            let p = p * sign;
            match out.0.iter_mut().find(|(o, _)| o.dim == a.dim) {
                Some(o) => {
                    factor *= Unit::of(a.clone()).ratio(&Unit::of(o.0.clone()))?.powi(p);
                    o.1 += p;
                }
                None => out.0.push((a.clone(), p)),
            }
        }
        out.0.retain(|x| x.1 != 0);
        if out.dim() == NONE && !out.0.is_empty() {
            factor *= out.ratio(&Unit::default())?;
            out.0.clear();
        }
        Ok((out, factor))
    }
}

type Row = (&'static str, &'static str, f64);

// Each row: symbol, space-separated aliases, size in base units. A `+` marks a word that is pluralised.
const LENGTH: &[Row] = &[
    ("nm", "nanometer nanometre", 1e-9),
    ("µm", "um μm micrometer micrometre micron", 1e-6),
    ("mm", "millimeter millimetre", 1e-3),
    ("cm", "centimeter centimetre", 1e-2),
    ("dm", "decimeter decimetre", 0.1),
    ("m", "meter metre", 1.0),
    ("km", "kilometer kilometre", 1e3),
    ("in", "inch inches", 0.0254),
    ("ft", "foot feet", 0.3048),
    ("yd", "yard", 0.9144),
    ("mi", "mile", 1609.344),
    ("nmi", "nauticalmile", 1852.0),
    ("au", "", 149_597_870_700.0),
    ("ly", "lightyear", 9_460_730_472_580_800.0),
];
const MASS: &[Row] = &[
    ("µg", "ug μg mcg microgram", 1e-9),
    ("mg", "milligram", 1e-6),
    ("g", "gram", 1e-3),
    ("kg", "kilogram kilo", 1.0),
    ("t", "tonne", 1000.0),
    ("oz", "ounce", 0.028349523125),
    ("lb", "lbs pound", 0.45359237),
    ("st", "stone", 6.35029318),
    ("ton", "", 907.18474),
    ("ct", "carat", 2e-4),
];
const SECONDS: &[Row] = &[
    ("ns", "nanosecond", 1e-9),
    ("µs", "us μs microsecond", 1e-6),
    ("ms", "millisecond", 1e-3),
    ("s", "sec secs second", 1.0),
    ("min", "mins minute", 60.0),
    ("h", "hr hrs hour", 3600.0),
    ("+day", "d", 86400.0),
    ("+week", "wk", 604800.0),
    ("+fortnight", "", 1_209_600.0),
    ("+month", "", 2_629_800.0),
    ("+quarter", "", 7_889_400.0),
    ("+year", "yr", 31_557_600.0),
    ("+decade", "", 315_576_000.0),
    ("+century", "centuries", 3_155_760_000.0),
];
const VOLUME: &[Row] = &[
    ("ml", "mL milliliter millilitre cc", 1e-6),
    ("cl", "cL centiliter centilitre", 1e-5),
    ("dl", "dL deciliter decilitre", 1e-4),
    ("L", "l liter litre", 1e-3),
    ("tsp", "teaspoon", 4.92892159375e-6),
    ("tbsp", "tablespoon", 1.478676478125e-5),
    ("floz", "", 2.95735295625e-5),
    ("+cup", "", 2.365882365e-4),
    ("pt", "pint", 4.73176473e-4),
    ("qt", "quart", 9.46352946e-4),
    ("gal", "gallon", 3.785411784e-3),
];
const AREA: &[Row] = &[
    ("ha", "hectare", 1e4),
    ("+acre", "", 4046.8564224),
    ("m²", "m2 sqm", 1.0),
    ("km²", "km2 sqkm", 1e6),
    ("cm²", "cm2 sqcm", 1e-4),
    ("ft²", "ft2 sqft", 0.09290304),
    ("mi²", "mi2 sqmi", 2_589_988.110336),
];
const CUBIC: &[Row] = &[("m³", "m3", 1.0), ("cm³", "cm3", 1e-6), ("ft³", "ft3", 0.028316846592)];
const DATA: &[Row] = &[
    ("bit", "", 0.125),
    ("kbit", "kb", 125.0),
    ("Mbit", "Mb megabit", 125e3),
    ("Gbit", "Gb gigabit", 125e6),
    ("B", "byte", 1.0),
    ("kB", "KB kilobyte", 1e3),
    ("MB", "mb megabyte", 1e6),
    ("GB", "gb gigabyte", 1e9),
    ("TB", "tb terabyte", 1e12),
    ("PB", "pb petabyte", 1e15),
    ("KiB", "kib kibibyte", 1024.0),
    ("MiB", "mib mebibyte", 1_048_576.0),
    ("GiB", "gib gibibyte", 1_073_741_824.0),
    ("TiB", "tib tebibyte", 1_099_511_627_776.0),
];
const DATA_RATE: &[Row] = &[("kbps", "", 125.0), ("Mbps", "mbps", 125e3), ("Gbps", "gbps", 125e6)];
const SPEED: &[Row] = &[("mph", "", 0.44704), ("km/h", "kph kmh", 1.0 / 3.6), ("kn", "knot", 1852.0 / 3600.0)];
const ENERGY: &[Row] = &[
    ("J", "joule", 1.0),
    ("kJ", "kj kilojoule", 1e3),
    ("MJ", "megajoule", 1e6),
    ("cal", "calorie", 4.184),
    ("kcal", "kilocalorie", 4184.0),
    ("Wh", "wh", 3600.0),
    ("kWh", "kwh", 3.6e6),
    ("MWh", "mwh", 3.6e9),
    ("BTU", "btu", 1055.05585262),
    ("eV", "ev", 1.602176634e-19),
];
const POWER: &[Row] = &[
    ("mW", "milliwatt", 1e-3),
    ("W", "w watt", 1.0),
    ("kW", "kw kilowatt", 1e3),
    ("MW", "megawatt", 1e6),
    ("GW", "gigawatt", 1e9),
    ("hp", "horsepower", 745.699871582),
];
const PRESSURE: &[Row] = &[
    ("Pa", "pa pascal", 1.0),
    ("hPa", "hpa", 100.0),
    ("kPa", "kpa", 1e3),
    ("MPa", "", 1e6),
    ("bar", "", 1e5),
    ("mbar", "", 100.0),
    ("psi", "", 6894.757293168),
    ("atm", "", 101_325.0),
    ("mmHg", "mmhg", 133.322387415),
];
const FORCE: &[Row] = &[("N", "newton", 1.0), ("kN", "", 1e3), ("lbf", "", 4.4482216152605)];
const FREQUENCY: &[Row] = &[
    ("Hz", "hz hertz", 1.0),
    ("kHz", "khz", 1e3),
    ("MHz", "mhz", 1e6),
    ("GHz", "ghz", 1e9),
    ("rpm", "", 1.0 / 60.0),
];
const DEG: f64 = std::f64::consts::PI / 180.0;
const ANGLES: &[Row] = &[
    ("°", "deg degree", DEG),
    ("rad", "radian", 1.0),
    ("grad", "gradian", DEG * 0.9),
    ("arcmin", "", DEG / 60.0),
    ("arcsec", "", DEG / 3600.0),
    ("+turn", "", DEG * 360.0),
];
const CURRENT: &[Row] = &[("mA", "", 1e-3), ("A", "amp ampere", 1.0)];
const VOLTAGE: &[Row] = &[("mV", "", 1e-3), ("V", "volt", 1.0), ("kV", "", 1e3)];

static BUILTIN: LazyLock<HashMap<String, Arc<Atom>>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    let groups: &[(&[Row], Dim)] = &[
        (LENGTH, [1, 0, 0, 0, 0, 0, 0, 0]),
        (MASS, [0, 1, 0, 0, 0, 0, 0, 0]),
        (SECONDS, TIME),
        (AREA, [2, 0, 0, 0, 0, 0, 0, 0]),
        (VOLUME, [3, 0, 0, 0, 0, 0, 0, 0]),
        (CUBIC, [3, 0, 0, 0, 0, 0, 0, 0]),
        (DATA, [0, 0, 0, 0, 1, 0, 0, 0]),
        (DATA_RATE, [0, 0, -1, 0, 1, 0, 0, 0]),
        (SPEED, [1, 0, -1, 0, 0, 0, 0, 0]),
        (ENERGY, [2, 1, -2, 0, 0, 0, 0, 0]),
        (POWER, [2, 1, -3, 0, 0, 0, 0, 0]),
        (PRESSURE, [-1, 1, -2, 0, 0, 0, 0, 0]),
        (FORCE, [1, 1, -2, 0, 0, 0, 0, 0]),
        (FREQUENCY, [0, 0, -1, 0, 0, 0, 0, 0]),
        (ANGLES, ANGLE),
        (CURRENT, [0, 0, 0, 0, 0, 0, 0, 1]),
        (VOLTAGE, [2, 1, -3, 0, 0, 0, 0, -1]),
    ];
    for (rows, dim) in groups {
        for (symbol, aliases, scale) in *rows {
            let word = symbol.starts_with('+');
            let symbol = symbol.trim_start_matches('+');
            let atom = Arc::new(Atom { symbol: symbol.into(), dim: *dim, scale: *scale, offset: 0.0, word });
            if word {
                map.insert(format!("{symbol}s"), atom.clone());
            }
            map.insert(symbol.into(), atom.clone());
            for alias in aliases.split_whitespace() {
                map.insert(alias.into(), atom.clone());
                // Plurals of spelled-out names ("meters"), not of abbreviations.
                if alias.len() > 3 || alias == "amp" || alias == "deg" {
                    map.entry(format!("{alias}s")).or_insert_with(|| atom.clone());
                }
            }
        }
    }
    let temps: [(&str, &[&str], f64, f64); 3] = [
        ("°C", &["C", "celsius"], 1.0, 273.15),
        ("°F", &["F", "fahrenheit"], 5.0 / 9.0, 459.67 * 5.0 / 9.0),
        ("K", &["kelvin"], 1.0, 0.0),
    ];
    for (symbol, aliases, scale, offset) in temps {
        let dim = [0, 0, 0, 1, 0, 0, 0, 0];
        let atom = Arc::new(Atom { symbol: symbol.into(), dim, scale, offset, word: false });
        for name in aliases.iter().chain([&symbol]) {
            map.insert(name.to_string(), atom.clone());
        }
    }
    map
});

/// Currencies that work before any exchange rates have been downloaded. Lower case is accepted too.
const COMMON_CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "NZD", "CNY", "HKD", "SGD", "INR", "KRW", "SEK", "NOK", "DKK",
    "PLN", "CZK", "HUF", "RON", "UAH", "RUB", "TRY", "ILS", "AED", "SAR", "ZAR", "BRL", "MXN", "ARS", "CLP", "COP",
    "THB", "IDR", "MYR", "PHP", "VND", "TWD", "EGP", "NGN", "KES", "PKR", "BTC", "ETH",
];

fn currency_code(name: &str, rates: Option<&HashMap<String, f64>>) -> Option<String> {
    let word = match name.to_lowercase().as_str() {
        "dollar" | "dollars" => Some("USD"),
        "euro" | "euros" => Some("EUR"),
        "yen" => Some("JPY"),
        "rupee" | "rupees" => Some("INR"),
        "zł" | "zloty" => Some("PLN"),
        "bitcoin" | "bitcoins" => Some("BTC"),
        "ethereum" | "ether" => Some("ETH"),
        _ => None,
    };
    if let Some(code) = word {
        return Some(code.into());
    }
    let upper = name.to_uppercase();
    if COMMON_CURRENCIES.contains(&upper.as_str()) {
        return Some(upper);
    }
    let known = name == upper && rates.is_some_and(|r| r.contains_key(&name.to_lowercase()));
    known.then_some(upper)
}

/// Everything that can follow a number: built-in units, custom units and currencies.
#[derive(Default)]
pub struct Units {
    pub custom: HashMap<String, Arc<Atom>>,
    /// Units of each currency per US dollar, keyed by lower-case code.
    pub rates: Option<HashMap<String, f64>>,
}

impl Units {
    pub fn currency(&self, code: &str) -> Arc<Atom> {
        let rate = self.rates.as_ref().and_then(|r| r.get(&code.to_lowercase()));
        let scale = rate.map_or(f64::NAN, |r| 1.0 / r);
        Arc::new(Atom { symbol: code.into(), dim: MONEY, scale, offset: 0.0, word: false })
    }

    pub fn get(&self, name: &str) -> Option<Arc<Atom>> {
        if let Some(a) = self.custom.get(name).or_else(|| BUILTIN.get(name)) {
            return Some(a.clone());
        }
        if let Some(code) = currency_code(name, self.rates.as_ref()) {
            return Some(self.currency(&code));
        }
        BUILTIN.get(&name.to_lowercase()).cloned()
    }

    /// Names offered by autocomplete.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let all = self.custom.keys().chain(BUILTIN.keys()).map(String::as_str);
        all.chain(COMMON_CURRENCIES.iter().copied())
    }
}
