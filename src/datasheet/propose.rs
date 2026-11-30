//! Candidate from values proposed by the AI assistant (tool `propose_component`).
//!
//! The assistant reads the datasheet (e.g. the output of [`super::relevant_excerpt`]) and sends
//! every value with its unit as printed, the page and the quoted line. [`propose`] checks the
//! keys, units and plausible ranges, converts to SI and returns a candidate whose values are
//! all [`FieldStatus::Unconfirmed`] with origin [`Origin::Assistant`]. It never stores anything.

use serde::{Deserialize, Serialize};

use super::checks::cross_check;
use super::keys::{FieldKey, Requirement};
use super::units::{exponent_to_si, guess_dimension, scale};
use super::{
    check_range, CandidateField, Condition, DatasheetCandidate, DatasheetError, DeviceKind,
    FieldStatus, Origin, Statistic,
};

/// Largest number of fields of one proposal.
pub const MAX_PROPOSED_FIELDS: usize = 64;

/// A test condition as printed, e.g. `{symbol: "Tj", value: 25, unit: "°C"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposedCondition {
    /// Symbol as printed, e.g. `"V_GS"`.
    pub symbol: String,
    /// Value in `unit`.
    pub value: f64,
    /// Unit as printed (e.g. `"V"`, `"°C"`, `"A/µs"`).
    pub unit: String,
}

/// One proposed value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposedField {
    /// Field key name (see [`FieldKey`], e.g. `"r_ds_on_25"`).
    pub key: String,
    /// Value in `unit` as printed.
    pub value: f64,
    /// Unit as printed (e.g. `"mΩ"`, `"µJ"`, `"°C/W"`); empty for dimensionless keys.
    #[serde(default)]
    pub unit: String,
    /// 1-based page number.
    pub page: u32,
    /// The line of the datasheet the value was read from, verbatim.
    pub quote: String,
    /// Test conditions printed with the value.
    #[serde(default)]
    pub conditions: Vec<ProposedCondition>,
    /// Column: `min`, `typ`, `max`, `rating` (default `unknown`).
    #[serde(default = "unknown")]
    pub statistic: Statistic,
}

fn unknown() -> Statistic {
    Statistic::Unknown
}

/// Part metadata and values proposed by the assistant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalInput {
    /// `mosfet` or `igbt`.
    pub device_kind: DeviceKind,
    /// Part number as printed.
    pub part_number: String,
    /// Manufacturer as printed.
    pub manufacturer: String,
    /// Datasheet title as printed.
    pub document_title: String,
    /// Manufacturer document number, if any.
    #[serde(default)]
    pub document_number: Option<String>,
    /// Revision as printed.
    pub revision: String,
    /// The values.
    pub fields: Vec<ProposedField>,
}

/// Checks and converts a proposal into an unconfirmed candidate.
///
/// Checks: every key is known and applies to the device kind; no key twice; at most
/// [`MAX_PROPOSED_FIELDS`] fields; the unit is a spelling of the key's dimension
/// ([`super::units::Dimension`]); the SI value is finite and inside the key's plausible range
/// ([`super::KeySpec::range`]); page ≥ 1 and a non-blank quote; condition units are known.
///
/// # Errors
///
/// The first failed check as [`DatasheetError`].
pub fn propose(input: &ProposalInput) -> Result<DatasheetCandidate, DatasheetError> {
    if input.fields.len() > MAX_PROPOSED_FIELDS {
        return Err(DatasheetError::Inconsistent(format!(
            "at most {MAX_PROPOSED_FIELDS} fields per proposal, got {}",
            input.fields.len()
        )));
    }
    let mut fields: Vec<CandidateField> = Vec::new();
    for f in &input.fields {
        let key =
            FieldKey::parse(&f.key).ok_or_else(|| DatasheetError::UnknownKey(f.key.clone()))?;
        if key.spec().requirement(input.device_kind) == Requirement::NotApplicable {
            return Err(DatasheetError::NotApplicable {
                key,
                device_kind: input.device_kind,
            });
        }
        if fields.iter().any(|g| g.key == key) {
            return Err(DatasheetError::DuplicateKey { key });
        }
        let dim = key.spec().dimension;
        let exp = exponent_to_si(&f.unit, dim).ok_or_else(|| DatasheetError::BadUnit {
            what: key.as_str(),
            unit: f.unit.clone(),
            expected: dim.si_unit(),
        })?;
        let value_si = scale(f.value, exp);
        check_range(key, value_si)?;
        if f.page == 0 || f.quote.trim().is_empty() {
            return Err(DatasheetError::MissingProvenance { key });
        }
        if !quote_contains_number(&f.quote, f.value) {
            return Err(DatasheetError::ValueNotInQuote {
                key,
                value: f.value,
            });
        }
        let mut conditions = Vec::new();
        for c in &f.conditions {
            let (cdim, ce) = guess_dimension(&c.unit).ok_or_else(|| DatasheetError::BadUnit {
                what: format!("{key} condition {}", c.symbol),
                unit: c.unit.clone(),
                expected: "",
            })?;
            if !c.value.is_finite() {
                return Err(DatasheetError::Inconsistent(format!(
                    "{key} condition {}: value must be finite",
                    c.symbol
                )));
            }
            conditions.push(Condition {
                symbol: c.symbol.clone(),
                value_si: scale(c.value, ce),
                unit_si: cdim.si_unit().to_owned(),
                unit_in_document: c.unit.clone(),
            });
        }
        fields.push(CandidateField {
            key,
            value_si,
            unit_in_document: f.unit.clone(),
            statistic: f.statistic,
            conditions,
            page: Some(f.page),
            quote: f.quote.clone(),
            origin: Origin::Assistant,
            status: FieldStatus::Unconfirmed,
            note: None,
        });
    }
    fields.sort_by_key(|f| f.key);
    let candidate = DatasheetCandidate {
        device_kind: input.device_kind,
        part_number: input.part_number.clone(),
        manufacturer: input.manufacturer.clone(),
        document_title: input.document_title.clone(),
        document_number: input.document_number.clone(),
        revision: input.revision.clone(),
        fields,
        notes: Vec::new(),
    };
    // The assistant must re-read a value that fails a cross-check (lost prefix, two test
    // points); the heuristic only notes them.
    if let Some(finding) = cross_check(&candidate).into_iter().next() {
        return Err(DatasheetError::CrossCheck {
            key: finding.key,
            message: finding.message,
        });
    }
    Ok(candidate)
}

/// Numbers printed in `quote`, read two ways: with a comma between digits as decimal comma
/// (`1,2` = 1.2) and as thousands separator (`1,200` = 1200). Thin, narrow and no-break
/// spaces between digits are removed (`1 200` = 1200); signs are ignored.
fn quote_numbers(quote: &str) -> Vec<f64> {
    let chars: Vec<char> = quote.chars().collect();
    let mut cleaned = String::new();
    for (k, &c) in chars.iter().enumerate() {
        let between_digits = k > 0
            && chars[k - 1].is_ascii_digit()
            && chars.get(k + 1).is_some_and(|n| n.is_ascii_digit());
        if between_digits && matches!(c, '\u{2009}' | '\u{202f}' | '\u{a0}') {
            continue;
        }
        cleaned.push(c);
    }
    let mut out = Vec::new();
    for thousands in [false, true] {
        let cs: Vec<char> = cleaned.chars().collect();
        let mut s = String::new();
        for (k, &c) in cs.iter().enumerate() {
            if c == ',' && k > 0 && cs[k - 1].is_ascii_digit() {
                let digits_after = cs[k + 1..]
                    .iter()
                    .take_while(|d| d.is_ascii_digit())
                    .count();
                if digits_after > 0 {
                    if !thousands {
                        s.push('.');
                    } else if digits_after != 3 {
                        s.push(' ');
                    }
                    continue;
                }
            }
            s.push(c);
        }
        for token in s.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            let token = token.trim_matches('.');
            if let Ok(x) = token.parse::<f64>() {
                out.push(x);
            }
        }
    }
    out
}

/// `true` if `value` (or its magnitude) is one of the numbers printed in `quote`.
fn quote_contains_number(quote: &str, value: f64) -> bool {
    let v = value.abs();
    quote_numbers(quote)
        .iter()
        .any(|&x| (x - v).abs() <= 1e-12 * v.max(1e-300))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> ProposalInput {
        serde_json::from_value(serde_json::json!({
            "device_kind": "mosfet",
            "part_number": "example-mosfet-650v",
            "manufacturer": "Example Semiconductors (fictional)",
            "document_title": "example-mosfet-650v FIXTURE",
            "revision": "Revision 1.2",
            "fields": [
                { "key": "r_ds_on_25", "value": 45, "unit": "mΩ", "page": 2,
                  "quote": "RDS(on) VGS = 10 V, Tj = 25 °C – 45 60 mΩ", "statistic": "typ",
                  "conditions": [ { "symbol": "Tj", "value": 25, "unit": "°C" } ] },
                { "key": "e_on", "value": 120, "unit": "uJ", "page": 3, "quote": "Eon ... 120 µJ" }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn converts_to_si_and_stays_unconfirmed() {
        let c = propose(&input()).unwrap();
        let r = c.field(FieldKey::RDsOn25).unwrap();
        assert!((r.value_si - 0.045).abs() < 1e-15);
        assert_eq!(r.status, FieldStatus::Unconfirmed);
        assert_eq!(r.origin, Origin::Assistant);
        assert_eq!(r.conditions[0].unit_si, "°C");
        assert!((c.field(FieldKey::EOn).unwrap().value_si - 120e-6).abs() < 1e-18);
    }

    #[test]
    fn value_must_be_printed_in_the_quote() {
        assert!(quote_contains_number("RDS(on) – 45 60 mΩ", 45.0));
        assert!(quote_contains_number("RDS(on) – 0,045 0,06 Ω", 0.045));
        assert!(quote_contains_number("VDS 1\u{2009}200 V", 1200.0));
        assert!(quote_contains_number("VDS 1,200 V", 1200.0));
        assert!(quote_contains_number("Tj = −40 °C", -40.0));
        assert!(!quote_contains_number("RDS(on) – 45 60 mΩ", 4.5));
        assert!(!quote_contains_number("RDS(on) – 145 mΩ", 45.0));
        let mut i = input();
        i.fields[1].value = 125.0;
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::ValueNotInQuote { .. })
        ));
    }

    #[test]
    fn cross_checks_reject_lost_prefixes_and_two_test_points() {
        let tp = |a: f64| {
            vec![
                ProposedCondition {
                    symbol: "VDS".into(),
                    value: 400.0,
                    unit: "V".into(),
                },
                ProposedCondition {
                    symbol: "ID".into(),
                    value: a,
                    unit: "A".into(),
                },
            ]
        };
        let mut i = input();
        i.fields[1].conditions = tp(15.0);
        propose(&i).unwrap(); // 120 µJ / (400 V · 15 A) = 20 ns
        i.fields[1].unit = "mJ".into(); // m instead of µ: 20 µs > 10 µs
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::CrossCheck {
                key: FieldKey::EOn,
                ..
            })
        ));
        let mut i = input();
        i.fields[1].conditions = tp(15.0);
        i.fields.push(ProposedField {
            key: "e_off".into(),
            value: 35.0,
            unit: "µJ".into(),
            page: 3,
            quote: "Eoff VDS = 400 V, ID = 20 A – 35 – µJ".into(),
            conditions: tp(20.0),
            statistic: Statistic::Typ,
        });
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::CrossCheck {
                key: FieldKey::EOff,
                ..
            })
        ));
    }

    #[test]
    fn rejects_bad_input() {
        let mut i = input();
        i.fields[0].unit = "mJ".into();
        assert!(matches!(propose(&i), Err(DatasheetError::BadUnit { .. })));
        let mut i = input();
        i.fields[0].unit = "Ω".into(); // 45 Ω: prefix lost
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::Implausible { .. })
        ));
        let mut i = input();
        i.fields[1].page = 0;
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::MissingProvenance { .. })
        ));
        let mut i = input();
        i.fields[1].key = "r_ds_on_25".into();
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::DuplicateKey { .. })
        ));
        let mut i = input();
        i.fields[1].key = "v_ces_max".into();
        i.fields[1].unit = "V".into();
        assert!(matches!(
            propose(&i),
            Err(DatasheetError::NotApplicable { .. })
        ));
        let mut i = input();
        i.fields[1].key = "r_dson".into();
        assert!(matches!(propose(&i), Err(DatasheetError::UnknownKey(_))));
        let mut i = input();
        i.fields[0].conditions[0].unit = "furlong".into();
        assert!(matches!(propose(&i), Err(DatasheetError::BadUnit { .. })));
    }
}
