//! Unit conversion: `<expression> <unit> in|to|as|nach <unit>`.

use super::Locale;
use super::eval::evaluate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dim {
    Length,
    Mass,
    Data,
    Time,
    Temperature,
    Speed,
    Volume,
}

/// A unit: value in the base unit = value · factor + offset.
#[derive(Debug, PartialEq)]
pub struct Unit {
    /// Symbol shown in results.
    pub symbol: &'static str,
    /// Accepted spellings; the first ones are matched case-sensitively (data units), the rest
    /// case-insensitively.
    exact: &'static [&'static str],
    loose: &'static [&'static str],
    dim: Dim,
    factor: f64,
    offset: f64,
}

const fn u(
    symbol: &'static str,
    exact: &'static [&'static str],
    loose: &'static [&'static str],
    dim: Dim,
    factor: f64,
) -> Unit {
    Unit {
        symbol,
        exact,
        loose,
        dim,
        factor,
        offset: 0.0,
    }
}

static UNITS: &[Unit] = &[
    // Length (metre)
    u(
        "mm",
        &["mm"],
        &["millimeter", "millimetre", "millimeters"],
        Dim::Length,
        0.001,
    ),
    u(
        "cm",
        &["cm"],
        &["centimeter", "centimetre", "zentimeter"],
        Dim::Length,
        0.01,
    ),
    u(
        "m",
        &["m"],
        &["meter", "metre", "meters", "metres"],
        Dim::Length,
        1.0,
    ),
    u(
        "km",
        &["km"],
        &["kilometer", "kilometre", "kilometers"],
        Dim::Length,
        1000.0,
    ),
    u(
        "in",
        &["inch", "inches", "zoll", "\""],
        &["inch", "inches", "zoll"],
        Dim::Length,
        0.0254,
    ),
    u("ft", &["ft"], &["foot", "feet", "fuß"], Dim::Length, 0.3048),
    u("yd", &["yd"], &["yard", "yards"], Dim::Length, 0.9144),
    u(
        "mi",
        &["mi"],
        &["mile", "miles", "meile", "meilen"],
        Dim::Length,
        1609.344,
    ),
    u(
        "nmi",
        &["nmi"],
        &["nautical mile", "seemeile"],
        Dim::Length,
        1852.0,
    ),
    // Mass (kilogram)
    u("mg", &["mg"], &["milligram", "milligramm"], Dim::Mass, 1e-6),
    u("g", &["g"], &["gram", "gramm", "grams"], Dim::Mass, 0.001),
    u(
        "kg",
        &["kg"],
        &["kilogram", "kilogramm", "kilo"],
        Dim::Mass,
        1.0,
    ),
    u("t", &["t"], &["tonne", "tonnen", "ton"], Dim::Mass, 1000.0),
    u(
        "oz",
        &["oz"],
        &["ounce", "ounces", "unze"],
        Dim::Mass,
        0.028_349_523_125,
    ),
    u(
        "lb",
        &["lb", "lbs"],
        &["pound", "pounds", "pfund"],
        Dim::Mass,
        0.453_592_37,
    ),
    // Data (byte)
    u("bit", &["bit", "bits"], &["bit", "bits"], Dim::Data, 0.125),
    u("B", &["B"], &["byte", "bytes"], Dim::Data, 1.0),
    u(
        "kB",
        &["kB", "KB"],
        &["kilobyte", "kilobytes", "kb"],
        Dim::Data,
        1e3,
    ),
    u(
        "MB",
        &["MB"],
        &["megabyte", "megabytes", "mb"],
        Dim::Data,
        1e6,
    ),
    u(
        "GB",
        &["GB"],
        &["gigabyte", "gigabytes", "gb"],
        Dim::Data,
        1e9,
    ),
    u(
        "TB",
        &["TB"],
        &["terabyte", "terabytes", "tb"],
        Dim::Data,
        1e12,
    ),
    u("KiB", &["KiB"], &["kibibyte", "kib"], Dim::Data, 1024.0),
    u(
        "MiB",
        &["MiB"],
        &["mebibyte", "mib"],
        Dim::Data,
        1_048_576.0,
    ),
    u(
        "GiB",
        &["GiB"],
        &["gibibyte", "gib"],
        Dim::Data,
        1_073_741_824.0,
    ),
    u(
        "TiB",
        &["TiB"],
        &["tebibyte", "tib"],
        Dim::Data,
        1_099_511_627_776.0,
    ),
    u(
        "kbit",
        &["kbit", "kb/s", "Kbit"],
        &["kilobit"],
        Dim::Data,
        125.0,
    ),
    u(
        "Mbit",
        &["Mbit", "Mb", "Mbps"],
        &["megabit", "mbit"],
        Dim::Data,
        125_000.0,
    ),
    u(
        "Gbit",
        &["Gbit", "Gb", "Gbps"],
        &["gigabit", "gbit"],
        Dim::Data,
        125_000_000.0,
    ),
    // Time (second)
    u(
        "ms",
        &["ms"],
        &[
            "millisecond",
            "milliseconds",
            "millisekunde",
            "millisekunden",
        ],
        Dim::Time,
        0.001,
    ),
    u(
        "s",
        &["s", "sec"],
        &["second", "seconds", "sekunde", "sekunden"],
        Dim::Time,
        1.0,
    ),
    u(
        "min",
        &["min"],
        &["minute", "minutes", "minuten"],
        Dim::Time,
        60.0,
    ),
    u(
        "h",
        &["h"],
        &["hour", "hours", "stunde", "stunden", "std"],
        Dim::Time,
        3600.0,
    ),
    u(
        "d",
        &["d"],
        &["day", "days", "tag", "tage"],
        Dim::Time,
        86_400.0,
    ),
    u(
        "wk",
        &["wk"],
        &["week", "weeks", "woche", "wochen"],
        Dim::Time,
        604_800.0,
    ),
    // Speed (metre per second)
    u("m/s", &["m/s"], &["meters per second"], Dim::Speed, 1.0),
    u(
        "km/h",
        &["km/h", "kmh", "kph"],
        &["km/h"],
        Dim::Speed,
        1.0 / 3.6,
    ),
    u("mph", &["mph"], &["miles per hour"], Dim::Speed, 0.447_04),
    u(
        "kn",
        &["kn", "kt"],
        &["knot", "knots", "knoten"],
        Dim::Speed,
        1852.0 / 3600.0,
    ),
    // Volume (litre)
    u(
        "ml",
        &["ml", "mL"],
        &["milliliter", "millilitre"],
        Dim::Volume,
        0.001,
    ),
    u(
        "l",
        &["l", "L"],
        &["liter", "litre", "liters"],
        Dim::Volume,
        1.0,
    ),
    u(
        "gal",
        &["gal"],
        &["gallon", "gallons"],
        Dim::Volume,
        3.785_411_784,
    ),
    u(
        "cup",
        &["cup", "cups"],
        &["tasse"],
        Dim::Volume,
        0.236_588_236_5,
    ),
    // Temperature (kelvin): handled with offsets
    Unit {
        symbol: "°C",
        exact: &["°C", "C", "°c"],
        loose: &["celsius", "c"],
        dim: Dim::Temperature,
        factor: 1.0,
        offset: 273.15,
    },
    Unit {
        symbol: "°F",
        exact: &["°F", "F", "°f"],
        loose: &["fahrenheit", "f"],
        dim: Dim::Temperature,
        factor: 5.0 / 9.0,
        offset: 255.372_222_222_222_2,
    },
    Unit {
        symbol: "K",
        exact: &["K"],
        loose: &["kelvin"],
        dim: Dim::Temperature,
        factor: 1.0,
        offset: 0.0,
    },
];

fn find_unit(name: &str) -> Option<&'static Unit> {
    let name = name.trim();
    UNITS.iter().find(|u| u.exact.contains(&name)).or_else(|| {
        let lower = name.to_lowercase();
        UNITS.iter().find(|u| u.loose.iter().any(|l| *l == lower))
    })
}

/// A conversion result.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    pub value: f64,
    pub from: &'static str,
    pub result: f64,
    pub to: &'static str,
}

/// Converts `value` between two units of the same dimension.
pub fn convert(value: f64, from: &str, to: &str) -> Option<Conversion> {
    let (a, b) = (find_unit(from)?, find_unit(to)?);
    if a.dim != b.dim {
        return None;
    }
    let base = value * a.factor + a.offset;
    let result = (base - b.offset) / b.factor;
    result.is_finite().then_some(Conversion {
        value,
        from: a.symbol,
        result,
        to: b.symbol,
    })
}

/// Parses `<expression> <unit> <in|to|as|nach|->> <unit>`.
pub(super) fn parse_conversion(input: &str, locale: Locale) -> Option<Conversion> {
    let (left, target) = [" in ", " to ", " as ", " nach ", " -> ", " → ", " into "]
        .iter()
        .filter_map(|sep| input.rfind(sep).map(|i| (i, sep.len())))
        .max_by_key(|(i, _)| *i)
        .map(|(i, len)| (&input[..i], &input[i + len..]))?;
    find_unit(target)?;
    let left = left.trim();
    // The unit is the longest suffix of `left` that names a unit; the rest is the expression.
    let mut boundaries: Vec<usize> = left.char_indices().map(|(i, _)| i).collect();
    boundaries.push(left.len());
    for start in boundaries {
        let (expr, unit) = left.split_at(start);
        let unit = unit.trim();
        if unit.is_empty() || find_unit(unit).is_none() {
            continue;
        }
        let expr = expr.trim();
        let value = if expr.is_empty() {
            1.0
        } else {
            evaluate(expr, locale).ok()?
        };
        return convert(value, unit, target);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(s: &str) -> (f64, &'static str) {
        let c = parse_conversion(s, Locale::En).unwrap_or_else(|| panic!("{s}"));
        (c.result, c.to)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6 * b.abs().max(1.0)
    }

    #[test]
    fn conversions() {
        let (r, to) = conv("10 km in mi");
        assert!(close(r, 6.213_711_922), "{r}");
        assert_eq!(to, "mi");
        assert!(close(conv("5 GB in MiB").0, 4_768.371_582));
        assert!(close(conv("100 Mbit to MB").0, 12.5));
        assert!(close(conv("20 °C to F").0, 68.0));
        assert!(close(conv("-40 F in C").0, -40.0));
        assert!(close(conv("0 K in celsius").0, -273.15));
        assert!(close(conv("1.5h in min").0, 90.0));
        assert!(close(conv("100 km/h in mph").0, 62.137_119));
        assert!(close(conv("2*3 kg in lb").0, 13.227_735_731));
        assert!(close(conv("gallon in l").0, 3.785_411_784));
    }

    #[test]
    fn rejects_mismatches_and_unknown_units() {
        assert!(parse_conversion("10 km in kg", Locale::En).is_none());
        assert!(parse_conversion("10 bananas in km", Locale::En).is_none());
        assert!(parse_conversion("log in to vault", Locale::En).is_none());
        assert!(parse_conversion("10 km in", Locale::En).is_none());
    }

    #[test]
    fn german_input() {
        let c = parse_conversion("1,5 Stunden nach min", Locale::De).unwrap();
        assert!(close(c.result, 90.0));
    }
}
