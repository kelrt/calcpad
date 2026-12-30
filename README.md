# Calcpad

A notepad calculator for Linux, written in Rust. Type on the left, answers show up on the right.

Inspired by [Parsify Desktop](https://github.com/parsify-dev/desktop), a great notepad calculator that is now archived.
Calcpad started as a clone to practise Rust. It is written from scratch, contains no Parsify code, and isn't affiliated with the project.

## Install

    cargo install --path .

## Examples

    price = $20
    price * 3 + 10%             $66.00
    20 as % of 50               40%
    5 ft 3 in in cm             160.02 cm
    60 km/h * 45 min            45 km
    $50/hour * 8 hours in EUR
    2 weeks from tomorrow
    days until 25 December
    3pm London in New York

- `sum` and `avg` cover the lines above, up to the nearest `# heading`.
- `ans` is the previous result. `// text` is a comment.
- `7 % 3` is a remainder, `7% + 3` is a percentage.
- `2026-12-25` is a date, so put spaces around minus signs.
- `pound` is a weight. Use `£` or `GBP` for money.

Click a result to copy it. The other shortcuts are listed in Settings (`Ctrl+,`).

## Custom units and plugins

Add units in Settings, or in `~/.config/calcpad/config.toml`:

    [units]
    sprint = "2 weeks"

Plugins are [Rhai](https://rhai.rs) scripts in `~/.config/calcpad/plugins/`. Each function in them works in your sheets.
See [finance.rhai](examples/plugins/finance.rhai) for an example.

## Your data

Sheets are text files in `~/.local/share/calcpad/sheets/` and never leave your computer.
The only network request downloads exchange rates, which you can turn off in Settings.

## sway

Sway ignores "always on top". Use the scratchpad instead:

    for_window [app_id="calcpad"] floating enable, move scratchpad
    bindsym $mod+c [app_id="calcpad"] scratchpad show

## Credits

- [Parsify Desktop](https://github.com/parsify-dev/desktop) by its contributors (MIT): the idea and the feature set.
- [GeoNames](https://www.geonames.org) ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)): place names, reduced to a table of time zones.
- [fawazahmed0/exchange-api](https://github.com/fawazahmed0/exchange-api): exchange rates.
