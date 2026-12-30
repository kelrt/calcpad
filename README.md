# Calcpad

A notepad calculator for Linux. Write on the left, read the answers on the right. Native Rust, no browser inside.

## Build and run

    cargo build --release
    ./target/release/calcpad

## What you can write

| | Examples |
|---|---|
| Arithmetic | `(1 + 2) * 3`, `2^10`, `1,000 + 1`, `5k + 2M`, `7 mod 3`, `0xff`, `255 in hex` |
| Variables | `price = 20`, then `price * 3`; `ans` is the previous result |
| Percentages | `10% of 80`, `10% on 80`, `10% off 80`, `80 + 5%`, `20 as % of 50` |
| Units | `5 km in miles`, `5 ft 3 in in cm`, `60 km/h * 45 min`, `72 F in C`, `2 GB in MiB` |
| Money | `$20 in EUR`, `15 GBP + $5`, `$50/hour * 8 hours`, `$100 in BTC` |
| Dates | `today + 24 days`, `2 weeks from tomorrow`, `days until 25 December`, `2026-12-25 - today`, `next friday` |
| Time zones | `time in Tokyo`, `3pm London in New York`, `9:00 PST in CET` |
| Totals | `sum`, `avg`, `count`: the lines above, up to the nearest `#` heading |
| Functions | `sqrt` `cbrt` `abs` `round(x, digits)` `floor` `ceil` `min` `max` `sum` `avg` `median` `stdev` `sin` `cos` `tan` `ln` `log(x, base)` `exp` `fact` `gcd` `lcm` ... |
| Notes | `# heading`, `// comment`, `Rent: 500 * 2` |

Good to know:

- `7 % 3` is the remainder, because a value follows directly. `7% + 3` is a percentage. `mod` always means remainder.
- Inside a function call a comma separates arguments, so `max(1,000)` has two.
- `2026-12-25` is a date. For a subtraction, put spaces around the minus signs.
- A month or year added to a date follows the calendar. As a plain duration, a year is 365.25 days.
- `C` and `F` are temperatures, `pound` is a weight (use `£` or `GBP` for money), `K` is kelvin and `k` is thousand.
- A total skips percentages, dates and other totals.
- Results are floating point, accurate to about 15 digits.

## Shortcuts

`Ctrl+N` new sheet, `Ctrl+PgUp`/`PgDn` switch, `F2` rename, `Ctrl+Enter` copy this line's result, `Tab` accept a suggestion,
`Ctrl+B` sheet list, `Ctrl+Plus`/`Minus`/`0` text size, `Ctrl+,` settings, `Ctrl+Q` quit.
Click a result to copy it. Right-click a sheet to rename, move or delete it.

## Files

| | |
|---|---|
| `~/.local/share/calcpad/sheets/` | One text file per sheet. Deleted sheets go to `trash/` inside it. |
| `~/.config/calcpad/config.toml` | Settings, also editable in the app |
| `~/.config/calcpad/plugins/*.rhai` | Plugins |
| `~/.cache/calcpad/rates.json` | Last downloaded exchange rates, used when offline |

An older `notes.txt` is copied into the first sheet and otherwise left alone.

Custom units, in `config.toml` or Settings:

    [units]
    sprint = "2 weeks"
    dozen = "12"

Plugins are [Rhai](https://rhai.rs) scripts; see [`examples/plugins/finance.rhai`](examples/plugins/finance.rhai).
They get plain numbers (units are dropped) and return a number or text. They can't read files or use the network,
and are stopped if they run too long.

## Privacy

The only network request is a download of public exchange rates, at most every six hours; the source updates them daily.
Your sheets never leave your computer. You can switch the download off in Settings.

## sway

Sway ignores "always on top". To keep Calcpad floating, or on a scratchpad key:

    for_window [app_id="calcpad"] floating enable, move scratchpad
    bindsym $mod+c [app_id="calcpad"] scratchpad show

## Credits

- Place names and time zones from [GeoNames](https://www.geonames.org), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), reduced to a name-to-zone table.
- Exchange rates from [fawazahmed0/exchange-api](https://github.com/fawazahmed0/exchange-api).
- Feature set inspired by Parsify; Calcpad is a separate project with its own code and design, not affiliated with it.
