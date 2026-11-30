//! Units as printed in datasheets → SI.
//!
//! A unit is a base symbol with an optional SI prefix (`k`, `M`, `m`, `µ`/`μ`/`u`, `n`, `p`).
//! Accepted spellings per dimension are listed on [`Dimension`]. Temperatures stay in °C
//! (AGENTS.md rule 4); temperature differences in K.

use serde::{Deserialize, Serialize};

/// Physical dimension of a datasheet value, with its SI unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    /// Voltage in V. Spellings: `V` with prefixes (`kV`, `mV`).
    Voltage,
    /// Current in A. Spellings: `A` with prefixes (`kA`, `mA`).
    Current,
    /// Resistance in Ω. Spellings: `Ω`, `Ohm`, `ohm`, `Ohms` with prefixes (`mΩ`, `mOhm`, `kΩ`).
    Resistance,
    /// Charge in C. Spellings: `C` with prefixes (`nC`, `µC`, `uC`, `pC`).
    Charge,
    /// Energy in J. Spellings: `J` or `Ws` with prefixes (`mJ`, `µJ`, `uJ`, `nJ`, `mWs`).
    Energy,
    /// Thermal resistance in K/W. Spellings: `K/W`, `°C/W`, `C/W`, and `K/kW`, `°C/kW` (= 1e-3 K/W).
    ThermalResistance,
    /// Temperature in °C. Spelling: `°C` (also `ºC`, `C` after a degree sign was lost).
    Temperature,
    /// Time in s. Spellings: `s` with prefixes (`ms`, `µs`, `us`, `ns`).
    Time,
    /// Relative temperature coefficient in 1/K. Spellings: `1/K`, `%/K` (= 0.01 1/K).
    PerKelvin,
    /// Absolute temperature coefficient of a voltage in V/K. Spellings: `V/K`, `mV/K`.
    VoltPerKelvin,
    /// Current slope in A/s. Spellings: `A/s`, `A/µs`, `A/us`, `A/ns`.
    CurrentSlope,
    /// Dimensionless number. Spellings: empty, `1`, `-`.
    Dimensionless,
}

impl Dimension {
    /// The SI unit symbol used in candidates and tool results.
    pub fn si_unit(self) -> &'static str {
        match self {
            Dimension::Voltage => "V",
            Dimension::Current => "A",
            Dimension::Resistance => "Ω",
            Dimension::Charge => "C",
            Dimension::Energy => "J",
            Dimension::ThermalResistance => "K/W",
            Dimension::Temperature => "°C",
            Dimension::Time => "s",
            Dimension::PerKelvin => "1/K",
            Dimension::VoltPerKelvin => "V/K",
            Dimension::CurrentSlope => "A/s",
            Dimension::Dimensionless => "1",
        }
    }
}

/// Decimal exponent of an SI prefix, or `None`.
fn prefix_exp(p: &str) -> Option<i32> {
    Some(match p {
        "" => 0,
        "k" => 3,
        "M" => 6,
        "m" => -3,
        "\u{b5}" | "u" => -6,
        "n" => -9,
        "p" => -12,
        _ => return None,
    })
}

/// Normalises spacing and look-alike characters of a unit string: removes spaces, maps the
/// Greek small mu to the micro sign and `Ohm` spellings to `Ω`.
fn normalise(unit: &str) -> String {
    let mut u: String = unit.chars().filter(|c| !c.is_whitespace()).collect();
    u = u
        .replace('\u{3bc}', "\u{b5}") // Greek mu → micro sign
        .replace('\u{ba}', "\u{b0}") // ordinal indicator → degree sign
        .replace('\u{2126}', "\u{3a9}"); // ohm sign → Greek capital omega
    for ohm in ["Ohms", "ohms", "Ohm", "ohm", "OHM"] {
        if u.ends_with(ohm) {
            u.truncate(u.len() - ohm.len());
            u.push('Ω');
            break;
        }
    }
    u
}

/// Splits `unit` into prefix and one of `bases`; returns the prefix exponent.
fn prefixed(unit: &str, bases: &[&str]) -> Option<i32> {
    bases
        .iter()
        .find_map(|b| unit.strip_suffix(b).and_then(prefix_exp))
}

/// Decimal exponent `e` that converts a value in `unit` to the SI unit of `dim`
/// (value_si = value · 10^e), or `None` if `unit` is not a spelling of `dim`. Every accepted
/// unit is a power of ten of the SI unit.
pub fn exponent_to_si(unit: &str, dim: Dimension) -> Option<i32> {
    let u = normalise(unit);
    match dim {
        Dimension::Voltage => prefixed(&u, &["V"]),
        Dimension::Current => prefixed(&u, &["A"]),
        Dimension::Resistance => prefixed(&u, &["\u{3a9}"]),
        Dimension::Charge => {
            if u.contains('\u{b0}') {
                None
            } else {
                prefixed(&u, &["C"])
            }
        }
        // Ws = J (mWs = mJ).
        Dimension::Energy => prefixed(&u, &["J", "Ws", "W\u{b7}s"]),
        Dimension::ThermalResistance => match u.as_str() {
            "K/W" | "\u{b0}C/W" | "C/W" => Some(0),
            "K/kW" | "\u{b0}C/kW" => Some(-3),
            _ => None,
        },
        Dimension::Temperature => match u.as_str() {
            "\u{b0}C" | "C" => Some(0),
            _ => None,
        },
        Dimension::Time => prefixed(&u, &["s"]),
        Dimension::PerKelvin => match u.as_str() {
            "1/K" | "K^-1" | "K-1" | "1/\u{b0}C" => Some(0),
            "%/K" | "%/\u{b0}C" => Some(-2),
            _ => None,
        },
        Dimension::VoltPerKelvin => match u.as_str() {
            "V/K" | "V/\u{b0}C" => Some(0),
            "mV/K" | "mV/\u{b0}C" => Some(-3),
            _ => None,
        },
        Dimension::CurrentSlope => {
            let (num, den) = u.split_once('/')?;
            // A/µs = 10^6 A/s: the prefix of the denominator counts negatively.
            Some(prefixed(num, &["A"])? - prefixed(den, &["s"])?)
        }
        Dimension::Dimensionless => match u.as_str() {
            "" | "1" | "-" => Some(0),
            _ => None,
        },
    }
}

/// Factor that converts a value in `unit` to the SI unit of `dim` (value_si ≈ value · factor),
/// or `None` if `unit` is not a spelling of `dim`. For the conversion itself use [`to_si`],
/// which is exact to the last bit for decimal inputs.
pub fn factor_to_si(unit: &str, dim: Dimension) -> Option<f64> {
    exponent_to_si(unit, dim).map(|e| 10f64.powi(e))
}

/// Applies a decimal exponent: multiplies by 10^e for e ≥ 0, divides by 10^−e otherwise, so
/// that `120 µJ` becomes exactly the double nearest to 1.2e-4 (10^k is exact for k ≤ 22).
pub fn scale(value: f64, exp: i32) -> f64 {
    if exp >= 0 {
        value * 10f64.powi(exp)
    } else {
        value / 10f64.powi(-exp)
    }
}

/// Converts `value` in `unit` to the SI unit of `dim`, or `None` if `unit` is not a spelling
/// of `dim`.
pub fn to_si(value: f64, unit: &str, dim: Dimension) -> Option<f64> {
    exponent_to_si(unit, dim).map(|e| scale(value, e))
}

/// Dimensions tried by [`guess_dimension`], most specific first (`°C/W` before `°C`, `V/K`
/// before `V`).
const GUESS_ORDER: [Dimension; 11] = [
    Dimension::ThermalResistance,
    Dimension::PerKelvin,
    Dimension::VoltPerKelvin,
    Dimension::CurrentSlope,
    Dimension::Temperature,
    Dimension::Resistance,
    Dimension::Energy,
    Dimension::Charge,
    Dimension::Voltage,
    Dimension::Current,
    Dimension::Time,
];

/// The dimension and SI exponent (see [`exponent_to_si`]) of a unit string, or `None` if it is not a known unit. Used for
/// test conditions, whose quantity is not known in advance. A bare `C` is read as °C (a lost
/// degree sign is more common in condition columns than a charge in coulomb).
pub fn guess_dimension(unit: &str) -> Option<(Dimension, i32)> {
    if unit.trim().is_empty() {
        return None;
    }
    GUESS_ORDER
        .iter()
        .find_map(|&d| exponent_to_si(unit, d).map(|e| (d, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-15 * b.abs().max(1.0)
    }

    #[test]
    fn prefixes_convert_to_si() {
        let cases = [
            ("mΩ", Dimension::Resistance, 1e-3),
            ("m Ω", Dimension::Resistance, 1e-3),
            ("mOhm", Dimension::Resistance, 1e-3),
            ("Ohm", Dimension::Resistance, 1.0),
            ("kΩ", Dimension::Resistance, 1e3),
            ("nC", Dimension::Charge, 1e-9),
            ("µC", Dimension::Charge, 1e-6),
            ("µJ", Dimension::Energy, 1e-6),
            ("μJ", Dimension::Energy, 1e-6),
            ("uJ", Dimension::Energy, 1e-6),
            ("mJ", Dimension::Energy, 1e-3),
            ("K/W", Dimension::ThermalResistance, 1.0),
            ("K/kW", Dimension::ThermalResistance, 1e-3),
            ("mWs", Dimension::Energy, 1e-3),
            ("Ws", Dimension::Energy, 1.0),
            ("°C/W", Dimension::ThermalResistance, 1.0),
            ("kV", Dimension::Voltage, 1e3),
            ("mA", Dimension::Current, 1e-3),
            ("ms", Dimension::Time, 1e-3),
            ("%/K", Dimension::PerKelvin, 0.01),
            ("mV/K", Dimension::VoltPerKelvin, 1e-3),
            ("A/µs", Dimension::CurrentSlope, 1e6),
            ("°C", Dimension::Temperature, 1.0),
        ];
        for (u, d, f) in cases {
            let got = factor_to_si(u, d).unwrap_or_else(|| panic!("{u}"));
            assert!(close(got, f), "{u}: {got} != {f}");
        }
    }

    #[test]
    fn conversion_is_exact_for_decimal_values() {
        assert_eq!(to_si(120.0, "µJ", Dimension::Energy), Some(120e-6));
        assert_eq!(to_si(45.0, "mΩ", Dimension::Resistance), Some(0.045));
        assert_eq!(to_si(68.0, "nC", Dimension::Charge), Some(68e-9));
        assert_eq!(
            to_si(250.0, "K/kW", Dimension::ThermalResistance),
            Some(0.25)
        );
        assert_eq!(to_si(9.5, "mWs", Dimension::Energy), Some(9.5e-3));
        assert_eq!(to_si(450.0, "nC", Dimension::Charge), Some(450e-9));
        assert!((to_si(0.78, "%/K", Dimension::PerKelvin).unwrap() - 0.0078).abs() < 1e-18);
        assert_eq!(to_si(100.0, "A/µs", Dimension::CurrentSlope), Some(1e8));
    }

    #[test]
    fn wrong_dimension_is_rejected() {
        assert_eq!(factor_to_si("mJ", Dimension::Charge), None);
        assert_eq!(factor_to_si("°C", Dimension::Charge), None);
        assert_eq!(factor_to_si("V", Dimension::Current), None);
        assert_eq!(factor_to_si("xΩ", Dimension::Resistance), None);
        assert_eq!(factor_to_si("mK/W", Dimension::ThermalResistance), None);
    }

    #[test]
    fn guessing_prefers_specific_units() {
        assert_eq!(
            guess_dimension("°C/W"),
            Some((Dimension::ThermalResistance, 0))
        );
        assert_eq!(guess_dimension("°C"), Some((Dimension::Temperature, 0)));
        assert_eq!(guess_dimension("V"), Some((Dimension::Voltage, 0)));
        assert_eq!(guess_dimension("nC"), Some((Dimension::Charge, -9)));
        assert_eq!(guess_dimension("to"), None);
    }
}
