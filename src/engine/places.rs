//! Finds the time zone for a city, country, abbreviation or IANA name.

use jiff::tz::TimeZone;
use std::collections::HashMap;
use std::sync::LazyLock;

static PLACES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for line in include_str!("../data/cities.tsv").lines().filter(|l| !l.starts_with('#')) {
        if let Some((zone, names)) = line.split_once('\t') {
            map.extend(names.split(',').map(|n| (n, zone)));
        }
    }
    let abbreviations = [
        ("utc", "UTC"),
        ("gmt", "Etc/GMT"),
        ("est", "America/New_York"),
        ("edt", "America/New_York"),
        ("et", "America/New_York"),
        ("cst", "America/Chicago"),
        ("cdt", "America/Chicago"),
        ("mst", "America/Denver"),
        ("mdt", "America/Denver"),
        ("pst", "America/Los_Angeles"),
        ("pdt", "America/Los_Angeles"),
        ("pt", "America/Los_Angeles"),
        ("bst", "Europe/London"),
        ("cet", "Europe/Paris"),
        ("cest", "Europe/Paris"),
        ("eet", "Europe/Athens"),
        ("ist", "Asia/Kolkata"),
        ("jst", "Asia/Tokyo"),
        ("kst", "Asia/Seoul"),
        ("aest", "Australia/Sydney"),
        ("aedt", "Australia/Sydney"),
        ("nyc", "America/New_York"),
    ];
    map.extend(abbreviations);
    map
});

pub fn find(name: &str) -> Option<TimeZone> {
    let key = name.to_lowercase();
    let zone = PLACES.get(key.as_str())?;
    TimeZone::get(zone).ok()
}
