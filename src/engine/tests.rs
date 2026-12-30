use super::format::NumberFormat;
use super::*;
use jiff::{civil::date, tz::TimeZone};

/// Wednesday 30 December 2026, 12:00 UTC, with made-up exchange rates.
fn ctx() -> Context {
    let now = date(2026, 12, 30).at(12, 0, 0, 0).to_zoned_datetime(TimeZone::UTC).unwrap();
    let mut c = Context::new(now);
    c.units.rates = Some([("usd", 1.0), ("eur", 0.5), ("gbp", 0.25), ("btc", 0.00001), ("doge", 10.0)].map(|(k, v)| (k.to_string(), v)).into());
    c
}

fn run_with(src: &str, ctx: &Context) -> Vec<String> {
    let f = NumberFormat::default();
    let lines = Document::evaluate(src, ctx).lines.into_iter().filter_map(|l| l.result);
    lines.map(|r| r.map_or_else(|e| format!("err: {e}"), |v| f.value(&v))).collect()
}

fn check(cases: &[(&str, &str)]) {
    let ctx = ctx();
    let bad: Vec<_> = cases
        .iter()
        .map(|(src, want)| (src, want, run_with(src, &ctx).pop().unwrap_or_default()))
        .filter(|(_, want, got)| *want != got)
        .collect();
    assert!(bad.is_empty(), "(input, wanted, got): {bad:#?}");
}

#[test]
fn numbers() {
    check(&[
        ("1 + 2 * 3", "7"),
        ("2 ^ 3 ^ 2", "512"),
        ("-2 ^ 2", "-4"),
        ("(1 + 2) * 3 # comment", "9"),
        ("(1 + 2) * 3 // comment", "9"),
        ("1_000 * 2", "2,000"),
        ("1,000 + 1", "1,001"),
        ("max(1, 7, 3) + sqrt(16)", "11"),
        ("max(1,200)", "200"),
        ("x = 5\ny = x * 2\nans + 1", "11"),
        ("0.1 + 0.2", "0.3"),
        ("10 / 4", "2.5"),
        ("5k + 2M", "2,005,000"),
        ("1e3 + 1", "1,001"),
        ("0xff + 0b11", "258"),
        ("255 in hex", "0xFF"),
        ("10 to binary", "0b1010"),
        ("10 plus 5 times 2", "20"),
        ("9 divided by 3", "3"),
        ("Rent: 500 * 2", "1,000"),
        ("round(3.14159, 2)", "3.14"),
        ("fact(5)", "120"),
        ("lcm(4, 6)", "12"),
        ("median(3, 1, 2)", "2"),
        ("0.00000012", "1.2e-7"),
    ]);
}

#[test]
fn percentages() {
    check(&[
        ("10% of 100", "10"),
        ("10% on 100", "110"),
        ("10% off 100", "90"),
        ("100 + 5%", "105"),
        ("100 - 5%", "95"),
        ("5% + 3%", "8%"),
        ("7 % 3", "1"),
        ("7 mod 3", "1"),
        ("20 as % of 50", "40%"),
        ("60 as % on 50", "20%"),
        ("40 as % off 50", "20%"),
        ("10% off $50", "$45.00"),
        ("0.25 as %", "25%"),
        ("5 + 10% of 100", "15"),
    ]);
}

#[test]
fn units() {
    check(&[
        ("5 km in miles", "3.106856 mi"),
        ("5 miles to km", "8.04672 km"),
        ("5 ft 3 in in cm", "160.02 cm"),
        ("10 in in cm", "25.4 cm"),
        ("20 C in F", "68°F"),
        ("20 celsius to K", "293.15 K"),
        ("60 km/h * 30 min", "30 km"),
        ("100 km / 2 h", "50 km/h"),
        ("90 km/h in mph", "55.923407 mph"),
        ("3 m * 4 m", "12 m²"),
        ("5 m^2 in ft²", "53.819552 ft²"),
        ("(3 m)^2", "9 m²"),
        ("sqrt(9 m^2)", "3 m"),
        ("1 L in ml", "1,000 ml"),
        ("2 GB in MB", "2,000 MB"),
        ("1 GiB in MiB", "1,024 MiB"),
        ("100 Mbps * 8 s in MB", "100 MB"),
        ("2 kWh in kJ", "7,200 kJ"),
        ("100 W * 5 h in kWh", "0.5 kWh"),
        ("1 atm in kPa", "101.325 kPa"),
        ("sin(90 deg)", "1"),
        ("180 deg in rad", "3.141593 rad"),
        ("2 pounds in kg", "0.907185 kg"),
        ("1.5 hours in min", "90 min"),
        ("1 week in days", "7 days"),
        ("3 kg + 500 g", "3.5 kg"),
        ("3 kg + 5 m", "err: can't convert m to kg"),
        ("10 km / 5 km", "2"),
        ("m = 3\nm * 2", "6"),
        ("n = 3\nn km", "3 km"),
        ("max(1 km, 500 m)", "1 km"),
    ]);
}

#[test]
fn money() {
    check(&[
        ("$20 in EUR", "€10.00"),
        ("20 USD to GBP", "£5.00"),
        ("€10 + $20", "€20.00"),
        ("$1,234.5", "$1,234.50"),
        ("20 € in $", "$40.00"),
        ("$100000 in BTC", "1.00 BTC"),
        ("$10 in BTC", "0.0001 BTC"),
        ("$1 in DOGE", "10.00 DOGE"),
        ("$50/hour * 8 hours", "$400.00"),
        ("$50 per hour * 30 min", "$25.00"),
        ("$5 + 3", "$8.00"),
        ("-$5", "-$5.00"),
        ("$20 in EUR + 5 EUR", "€15.00"),
        ("$5k", "$5,000.00"),
    ]);
}

#[test]
fn money_without_rates() {
    let mut c = ctx();
    c.units.rates = None;
    assert_eq!(run_with("$5 + $3\n$20 in EUR\n$50/hour * 2 hours", &c), ["$8.00", "err: no exchange rate for USD", "$100.00"]);
}

#[test]
fn dates() {
    check(&[
        ("today", "Wed 30 Dec 2026"),
        ("today + 24 days", "Sat 23 Jan 2027"),
        ("2 weeks from tomorrow", "Thu 14 Jan 2027"),
        ("3 days ago", "Sun 27 Dec 2026"),
        ("3 days from now", "Sat 2 Jan 2027, 12:00 UTC"),
        ("today + 1 month 3 days", "Tue 2 Feb 2027"),
        ("2026-12-25 - 2026-12-20", "5 days"),
        ("25 December 2027", "Sat 25 Dec 2027"),
        ("Dec 25, 2027 + 1 day", "Sun 26 Dec 2027"),
        ("days until 25 December", "360 days"),
        ("days until 31 Dec", "1 day"),
        ("days since 1 Dec 2026", "29 days"),
        ("weeks between 2026-01-01 and 2026-01-15", "2 weeks"),
        ("next friday", "Fri 1 Jan 2027"),
        ("last monday", "Mon 28 Dec 2026"),
        ("next month", "Sat 30 Jan 2027"),
        ("2026-02-31", "err: no such date"),
        ("now + 90 min", "Wed 30 Dec 2026, 13:30 UTC"),
        ("18:30 - 9:00", "9.5 h"),
        ("d = today\nd + 1 day", "Thu 31 Dec 2026"),
    ]);
}

#[test]
fn time_zones() {
    check(&[
        ("time in Tokyo", "Wed 30 Dec 2026, 21:00 JST"),
        ("now in New York", "Wed 30 Dec 2026, 07:00 EST"),
        ("3pm London in New York", "Wed 30 Dec 2026, 10:00 EST"),
        ("3:30 pm Paris in Los Angeles", "Wed 30 Dec 2026, 06:30 PST"),
        ("9:00 PST in CET", "Wed 30 Dec 2026, 18:00 CET"),
        ("time in São Paulo", "Wed 30 Dec 2026, 09:00 -03"),
        ("time in St. Louis", "Wed 30 Dec 2026, 06:00 CST"),
        ("time in Japan", "Wed 30 Dec 2026, 21:00 JST"),
        ("time in Europe/Paris", "Wed 30 Dec 2026, 13:00 CET"),
        ("time in Nowhereville", "err: unknown place 'Nowhereville'"),
        ("25:00", "err: no such time"),
    ]);
}

#[test]
fn line_totals() {
    check(&[
        ("10\n20\n\n30\nsum", "60"),
        ("10\n20\navg", "15"),
        ("99\n# Food\n10\n20\nsum", "30"),
        ("$10\n€5\ntotal", "$20.00"),
        ("10\n20\nsum\nsum", "30"),
        ("5 kg\n3 m\nsum", "err: can't convert m to kg"),
        ("tax = 10%\n100\nsum", "100"),
        ("# Empty\nsum", "err: nothing to add up"),
    ]);
}

#[test]
fn custom_units() {
    let mut c = ctx();
    let defs = [("sprint", "2 weeks"), ("dozen", "12"), ("release", "3 sprint"), ("bad", "3 blorps"), ("two words", "1 m")];
    let errors = c.set_custom_units(&defs.map(|(a, b)| (a.to_string(), b.to_string())).into());
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(run_with("2 sprint in days\n3 dozen\n1 release in weeks", &c), ["28 days", "36", "6 weeks"]);
}

#[test]
fn errors_never_panic() {
    let c = ctx();
    for src in ["1 / 0", "foo + 1", "(1 + 2", "1 +", "* 3", "5 km in", "3 = 4", "x =", "§", "sin()", "$", "today * 2"] {
        assert!(run_with(src, &c)[0].starts_with("err"), "{src}");
    }
    // Every prefix of awkward input, plus deep nesting.
    let long = "é°$5.. in 5 % of 0x 12:3 pm São-Paulo/2026-1-1 ^ next last (((days until - 31 Feb, 1e999 fact(1e9)";
    for i in 0..=long.chars().count() {
        run_with(&long.chars().take(i).collect::<String>(), &c);
        run_with(&long.chars().skip(i).collect::<String>(), &c);
    }
    run_with(&"(".repeat(50_000), &c);
    run_with(&"-".repeat(50_000), &c);
}
