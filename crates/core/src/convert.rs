//! Unit, temperature and currency conversion: `72 F in C`, `€200 in USD`.

use std::collections::HashMap;

/// (dimension, factor to the base unit, label, aliases)
const UNITS: &[(&str, f64, &str, &[&str])] = &[
    ("len", 0.001, "mm", &["mm", "millimeter", "millimeters"]),
    ("len", 0.01, "cm", &["cm", "centimeter", "centimeters"]),
    ("len", 1.0, "m", &["m", "meter", "meters", "metre", "metres"]),
    ("len", 1000.0, "km", &["km", "kms", "kilometer", "kilometers", "kilometre", "kilometres"]),
    ("len", 0.0254, "in", &["in", "inch", "inches", "\""]),
    ("len", 0.3048, "ft", &["ft", "foot", "feet", "'"]),
    ("len", 0.9144, "yd", &["yd", "yard", "yards"]),
    ("len", 1609.344, "mi", &["mi", "mile", "miles"]),
    ("mass", 0.000001, "mg", &["mg", "milligram", "milligrams"]),
    ("mass", 0.001, "g", &["g", "gram", "grams"]),
    ("mass", 1.0, "kg", &["kg", "kilo", "kilos", "kilogram", "kilograms"]),
    ("mass", 1000.0, "t", &["t", "tonne", "tonnes", "ton", "tons"]),
    ("mass", 0.028349523125, "oz", &["oz", "ounce", "ounces"]),
    ("mass", 0.45359237, "lb", &["lb", "lbs", "pound", "pounds"]),
    ("vol", 0.001, "mL", &["ml", "milliliter", "milliliters"]),
    ("vol", 1.0, "L", &["l", "liter", "liters", "litre", "litres"]),
    ("vol", 3.785411784, "gal", &["gal", "gallon", "gallons"]),
    ("vol", 0.2365882365, "cups", &["cup", "cups"]),
    ("vol", 0.01478676478125, "tbsp", &["tbsp", "tablespoon", "tablespoons"]),
    ("vol", 0.00492892159375, "tsp", &["tsp", "teaspoon", "teaspoons"]),
    ("area", 1.0, "m²", &["m2", "sqm", "m²"]),
    ("area", 1_000_000.0, "km²", &["km2", "sqkm", "km²"]),
    ("area", 0.09290304, "ft²", &["ft2", "sqft", "ft²"]),
    ("area", 10_000.0, "ha", &["ha", "hectare", "hectares"]),
    ("area", 4046.8564224, "acres", &["acre", "acres"]),
    ("speed", 1.0, "m/s", &["m/s", "mps"]),
    ("speed", 1.0 / 3.6, "km/h", &["km/h", "kmh", "kph"]),
    ("speed", 0.44704, "mph", &["mph"]),
    ("speed", 1852.0 / 3600.0, "kn", &["kn", "knot", "knots"]),
    ("data", 1.0, "B", &["b", "byte", "bytes"]),
    ("data", 1024.0, "KB", &["kb"]),
    ("data", 1_048_576.0, "MB", &["mb"]),
    ("data", 1_073_741_824.0, "GB", &["gb"]),
    ("data", 1_099_511_627_776.0, "TB", &["tb"]),
    ("time", 1.0, "s", &["s", "sec", "secs", "second", "seconds"]),
    ("time", 60.0, "min", &["min", "mins", "minute", "minutes"]),
    ("time", 3600.0, "h", &["h", "hr", "hrs", "hour", "hours"]),
    ("time", 86_400.0, "days", &["day", "days"]),
    ("time", 604_800.0, "weeks", &["week", "weeks"]),
];

const SYMBOLS: &[(&str, &str)] = &[
    ("$", "USD"),
    ("€", "EUR"),
    ("£", "GBP"),
    ("¥", "JPY"),
    ("₹", "INR"),
    ("฿", "THB"),
    ("₫", "VND"),
    ("៛", "KHR"),
    ("₩", "KRW"),
];

const CURRENCY_NAMES: &[(&str, &str)] = &[
    ("dollar", "USD"),
    ("dollars", "USD"),
    ("euro", "EUR"),
    ("euros", "EUR"),
    ("yen", "JPY"),
    ("yuan", "CNY"),
    ("riel", "KHR"),
    ("riels", "KHR"),
    ("baht", "THB"),
    ("dong", "VND"),
];

fn unit(name: &str) -> Option<&'static (&'static str, f64, &'static str, &'static [&'static str])> {
    UNITS.iter().find(|u| u.3.contains(&name))
}

fn temperature(name: &str) -> Option<char> {
    match name.trim_start_matches('°') {
        "c" | "celsius" => Some('C'),
        "f" | "fahrenheit" => Some('F'),
        "k" | "kelvin" => Some('K'),
        _ => None,
    }
}

fn currency(name: &str, rates: &HashMap<String, f64>) -> Option<String> {
    if let Some((_, code)) = SYMBOLS.iter().chain(CURRENCY_NAMES).find(|(n, _)| *n == name) {
        return Some((*code).to_string());
    }
    let code = name.to_ascii_uppercase();
    rates.contains_key(&code).then_some(code)
}

/// Split `"€200 in usd"` into (200, "€", "usd").
fn split(input: &str) -> Option<(f64, String, String)> {
    let s = input.trim().to_lowercase();
    let (left, to) = [" to ", " in ", " into ", " as "]
        .iter()
        .find_map(|sep| s.rsplit_once(sep))?;
    let left = left.trim();
    let start = left.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.')?;
    let prefix = left[..start].trim();
    let rest = &left[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '.' | ',')))
        .unwrap_or(rest.len());
    let amount: f64 = rest[..end].replace(',', "").parse().ok()?;
    let suffix = rest[end..].trim();
    let from = match (prefix.is_empty(), suffix.is_empty()) {
        (true, false) => suffix,
        (false, true) => prefix,
        _ => return None,
    };
    Some((amount, from.to_string(), to.trim().to_string()))
}

/// True when the query looks like a currency conversion, so rates are needed.
pub fn wants_currency(input: &str) -> bool {
    split(input).is_some_and(|(_, from, to)| {
        let known = |n: &str| {
            SYMBOLS.iter().chain(CURRENCY_NAMES).any(|(s, _)| *s == n)
                || (n.len() == 3 && n.chars().all(|c| c.is_ascii_alphabetic()))
        };
        (unit(&from).is_none() || unit(&to).is_none()) && known(&from) && known(&to)
    })
}

/// Returns the formatted answer. `rates` holds units per US dollar.
pub fn convert(input: &str, rates: &HashMap<String, f64>) -> Option<String> {
    let (amount, from, to) = split(input)?;

    if let (Some(a), Some(b)) = (temperature(&from), temperature(&to)) {
        let c = match a {
            'F' => (amount - 32.0) * 5.0 / 9.0,
            'K' => amount - 273.15,
            _ => amount,
        };
        let v = match b {
            'F' => c * 9.0 / 5.0 + 32.0,
            'K' => c + 273.15,
            _ => c,
        };
        let deg = |u: char| if u == 'K' { "K".to_string() } else { format!("°{u}") };
        return Some(format!("{} {}", round(v), deg(b)));
    }

    if let (Some(a), Some(b)) = (unit(&from), unit(&to)) {
        return (a.0 == b.0).then(|| format!("{} {}", round(amount * a.1 / b.1), b.2));
    }

    let (a, b) = (currency(&from, rates)?, currency(&to, rates)?);
    let v = amount / rates.get(&a)? * rates.get(&b)?;
    Some(format!("{} {b}", crate::calc::format((v * 100.0).round() / 100.0)))
}

fn round(v: f64) -> String {
    let digits = if v.abs() >= 1.0 { 4 } else { 8 };
    let m = 10f64.powi(digits);
    crate::calc::format((v * m).round() / m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> HashMap<String, f64> {
        [("USD", 1.0), ("EUR", 0.8), ("KHR", 4000.0)]
            .iter()
            .map(|(k, v)| (k.to_string(), *v))
            .collect()
    }

    fn run(s: &str) -> Option<String> {
        convert(s, &rates())
    }

    #[test]
    fn units() {
        assert_eq!(run("32°F in Celsius").as_deref(), Some("0 °C"));
        assert_eq!(run("72 F in C").as_deref(), Some("22.2222 °C"));
        assert_eq!(run("5 miles in km").as_deref(), Some("8.0467 km"));
        assert_eq!(run("10 in in cm").as_deref(), Some("25.4 cm"));
        assert_eq!(run("1 gb to mb").as_deref(), Some("1,024 MB"));
        assert_eq!(run("5 kg to km"), None);
    }

    #[test]
    fn money() {
        assert_eq!(run("€200 in USD").as_deref(), Some("250 USD"));
        assert_eq!(run("10 dollars to riel").as_deref(), Some("40,000 KHR"));
        assert!(wants_currency("$5 in eur"));
        assert!(!wants_currency("5 km in mi"));
        assert!(!wants_currency("notes in documents"));
    }
}
