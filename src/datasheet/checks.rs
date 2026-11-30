//! Cross-checks between values of a candidate that catch a lost or wrong unit prefix where the
//! single-value plausibility range cannot (physics review of P6-LIB-01, L1/L3).
//!
//! - **Switching energy vs. test point:** a switching energy is roughly
//!   E ≈ ½·V·I·(t_r + t_f) (linear voltage and current ramps; Graovac/Pürschel, *IGBT Power
//!   Losses Calculation Using the Data-Sheet Parameters*, Infineon AN v1.1, 2009, section 3), so
//!   the equivalent time t_eq = E/(V_test·I_test) is of the order of the switching times. Power
//!   devices switch in ~1 ns (GaN) to a few µs (large IGBT modules with high R_G); the accepted
//!   window is [`T_EQ_MIN`] … [`T_EQ_MAX`]. 25 µJ read as 25 J at 400 V / 15 A gives 4 ms and
//!   fails; read as 25 nJ gives 4 ps and fails. E_rec uses only the upper bound with the
//!   diode's test point (its capacitive part can be far below 1 ns).
//! - **On-state resistance vs. current:** R_DS(on)·I must stay below [`V_ON_MAX`]; a 45 mΩ
//!   part read as 45 Ω at 30 A would drop 1350 V.
//! - **Shared test point:** E_on and E_off (and the `e_test_*` keys) must state the same test
//!   conditions; the record has one test point for both.
//!
//! The heuristic extractor turns findings into notes (the user decides); [`super::propose`]
//! rejects them (the assistant must re-read the datasheet). [`super::confirm`] does not repeat
//! them: the user has seen the warnings in the checklist and confirmed or edited the values.

use super::keys::FieldKey;
use super::{CandidateField, Condition, DatasheetCandidate, Statistic};

/// Smallest accepted equivalent switching time E/(V·I) in s (0.1 ns). Fast GaN/SiC turn-off
/// reaches t_eq ≈ 1 ns, so the bound sits a decade lower; a µ→n slip (×1e-3) still lands in the
/// ps range. Not applied to E_rec, whose capacitive part (≈ Q_c/(2·I)) can be well below 1 ns.
pub const T_EQ_MIN: f64 = 1e-10;
/// Largest accepted equivalent switching time E/(V·I) in s (10 µs).
pub const T_EQ_MAX: f64 = 1e-5;
/// Largest accepted on-state voltage R_DS(on)·I in V (40 V). I_D at T_C = 25 °C is thermally
/// limited, V_on = √(P_tot·R_25/k) with k = R(150 °C)/R(25 °C) ≈ 2–2.6, which reaches ~15 V for
/// high-voltage Si MOSFETs (R_25 = 3 Ω, P_tot = 200 W); a lost "m" multiplies V_on by 1000.
pub const V_ON_MAX: f64 = 40.0;

/// A finding of the cross-checks: the key it concerns and a message for the reviewer.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// The value that is suspicious.
    pub key: FieldKey,
    /// What is wrong and what to check.
    pub message: String,
}

fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Kind of a test condition: current, voltage, T_j or gate resistance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CondKind {
    Current,
    Voltage,
    TJ,
    RG,
}

fn cond_kind(c: &Condition) -> Option<CondKind> {
    let s = compact(&c.symbol);
    match (c.unit_si.as_str(), s.as_str()) {
        ("A", "id" | "ic" | "if" | "icnom" | "i") => Some(CondKind::Current),
        ("V", "vds" | "vce" | "vdd" | "vcc" | "vdc" | "vr" | "vd" | "vbus" | "v") => {
            Some(CondKind::Voltage)
        }
        ("°C", "tj" | "tvj" | "tvjop") => Some(CondKind::TJ),
        ("Ω", s) if s.starts_with("rg") => Some(CondKind::RG),
        _ => None,
    }
}

fn cond(f: &CandidateField, kind: CondKind) -> Option<f64> {
    f.conditions
        .iter()
        .find(|c| cond_kind(c) == Some(kind))
        .map(|c| c.value_si)
}

fn differ(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9 * a.abs().max(b.abs())
}

/// Runs the cross-checks on `c` (see the module documentation).
pub fn cross_check(c: &DatasheetCandidate) -> Vec<Finding> {
    let mut out = Vec::new();
    let value = |k| c.field(k).map(|f| f.value_si);
    // Energy vs. test point: the e_test_* keys, else the energy row's own conditions.
    for key in [FieldKey::EOn, FieldKey::EOff, FieldKey::ETs, FieldKey::ERec] {
        let Some(f) = c.field(key) else { continue };
        let v = value(FieldKey::ETestVoltage).or_else(|| cond(f, CondKind::Voltage));
        let i = value(FieldKey::ETestCurrent).or_else(|| cond(f, CondKind::Current));
        let (Some(v), Some(i)) = (v, i) else { continue };
        if v <= 0.0 || i <= 0.0 || f.value_si <= 0.0 {
            continue;
        }
        let t_eq = f.value_si / (v * i);
        let t_min = if key == FieldKey::ERec { 0.0 } else { T_EQ_MIN };
        if !(t_min..=T_EQ_MAX).contains(&t_eq) {
            out.push(Finding {
                key,
                message: format!(
                    "{key} = {} J at {v} V, {i} A gives E/(V·I) = {t_eq:.3e} s, outside \
                     {T_EQ_MIN:e} … {T_EQ_MAX:e} s: check the unit prefix (µJ, mJ)",
                    f.value_si
                ),
            });
        }
    }
    // On-state voltage: I_D rating, else the switching test current, else the row's I_D.
    for key in [FieldKey::RDsOn25, FieldKey::RDsOnHot] {
        let Some(f) = c.field(key) else { continue };
        let i = value(FieldKey::IDNom)
            .or_else(|| value(FieldKey::ETestCurrent))
            .or_else(|| cond(f, CondKind::Current));
        let Some(i) = i else { continue };
        let v_on = f.value_si * i;
        if v_on > V_ON_MAX {
            out.push(Finding {
                key,
                message: format!(
                    "{key} = {} Ω at {i} A drops {v_on:.3e} V > {V_ON_MAX} V: check the unit \
                     prefix (mΩ)",
                    f.value_si
                ),
            });
        }
    }
    // One test point for E_on and E_off (and the e_test_* keys).
    if let (Some(on), Some(off)) = (c.field(FieldKey::EOn), c.field(FieldKey::EOff)) {
        for kind in [
            CondKind::Current,
            CondKind::Voltage,
            CondKind::TJ,
            CondKind::RG,
        ] {
            if let (Some(a), Some(b)) = (cond(on, kind), cond(off, kind)) {
                if differ(a, b) {
                    out.push(Finding {
                        key: FieldKey::EOff,
                        message: format!(
                            "e_on and e_off have different test conditions ({kind:?}: {a} vs \
                             {b}); the record has one test point for both"
                        ),
                    });
                }
            }
        }
    }
    for (kind, key) in [
        (CondKind::Current, FieldKey::ETestCurrent),
        (CondKind::Voltage, FieldKey::ETestVoltage),
        (CondKind::TJ, FieldKey::ETestTJ),
        (CondKind::RG, FieldKey::ETestRG),
    ] {
        let Some(t) = value(key) else { continue };
        for e in [FieldKey::EOn, FieldKey::EOff] {
            if let Some(x) = c.field(e).and_then(|f| cond(f, kind)) {
                if differ(x, t) {
                    out.push(Finding {
                        key,
                        message: format!(
                            "{key} = {t} differs from the {e} test condition {x}; the record \
                             has one test point"
                        ),
                    });
                }
            }
        }
    }
    out
}

/// Warnings of the import dialog for one field: cross-check findings plus the column check of
/// R_DS(on) (the record expects the typical value at 25 °C).
pub(crate) fn field_warnings(
    c: &DatasheetCandidate,
    findings: &[Finding],
    key: FieldKey,
) -> Vec<String> {
    let mut w: Vec<String> = findings
        .iter()
        .filter(|f| f.key == key)
        .map(|f| f.message.clone())
        .collect();
    if key == FieldKey::RDsOn25 {
        if let Some(f) = c.field(key) {
            match f.statistic {
                Statistic::Max | Statistic::Min => w.push(format!(
                    "this is the {} column; the record expects the typical R_DS(on) at 25 °C \
                     (the loss model scales it with T_j)",
                    if f.statistic == Statistic::Max {
                        "max"
                    } else {
                        "min"
                    }
                )),
                Statistic::Unknown => w.push(
                    "column unknown; the record expects the typical R_DS(on) at 25 °C".into(),
                ),
                _ => {}
            }
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datasheet::{DeviceKind, FieldStatus, Origin};

    fn field(key: FieldKey, value_si: f64, conditions: Vec<Condition>) -> CandidateField {
        CandidateField {
            key,
            value_si,
            unit_in_document: String::new(),
            statistic: Statistic::Typ,
            conditions,
            page: Some(1),
            quote: "q".into(),
            origin: Origin::Assistant,
            status: FieldStatus::Unconfirmed,
            note: None,
        }
    }

    fn c(fields: Vec<CandidateField>) -> DatasheetCandidate {
        DatasheetCandidate {
            device_kind: DeviceKind::Mosfet,
            part_number: String::new(),
            manufacturer: String::new(),
            document_title: String::new(),
            document_number: None,
            revision: String::new(),
            fields,
            notes: Vec::new(),
        }
    }

    fn cnd(symbol: &str, value_si: f64, unit_si: &str) -> Condition {
        Condition {
            symbol: symbol.into(),
            value_si,
            unit_si: unit_si.into(),
            unit_in_document: unit_si.into(),
        }
    }

    #[test]
    fn fast_devices_and_high_voltage_mosfets_pass() {
        // Review L5/L6, fictional values. GaN turn-off: t_eq = 1 ns at 400 V / 15 A → 6 µJ.
        let tp = || vec![cnd("VDS", 400.0, "V"), cnd("ID", 15.0, "A")];
        assert!(cross_check(&c(vec![field(FieldKey::EOff, 6e-6, tp())])).is_empty());
        // Capacitive E_rec of a SiC Schottky: Q_c/(2·I) = 30 nC/80 A = 0.375 ns at 400 V / 40 A → 6 µJ.
        let tp_d = || vec![cnd("VR", 400.0, "V"), cnd("IF", 40.0, "A")];
        assert!(cross_check(&c(vec![field(FieldKey::ERec, 6e-6, tp_d())])).is_empty());
        // High-voltage Si MOSFET: R_25 = 3 Ω, I_D = 5.2 A → 15.6 V on-state drop.
        let f = cross_check(&c(vec![
            field(FieldKey::IDNom, 5.2, vec![]),
            field(FieldKey::RDsOn25, 3.0, vec![]),
        ]));
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn energy_prefix_errors_are_found() {
        // Fictional values: 400 V, 15 A → V·I = 6 kW. 120 µJ → 20 ns (fine).
        let tp = || vec![cnd("VDS", 400.0, "V"), cnd("ID", 15.0, "A")];
        assert!(cross_check(&c(vec![field(FieldKey::EOn, 120e-6, tp())])).is_empty());
        // Lost µ: 25 J → 4.2 ms; wrong n: 25 nJ → 4.2 ps.
        for e in [25.0, 25e-9] {
            let f = cross_check(&c(vec![field(FieldKey::EOn, e, tp())]));
            assert_eq!(f.len(), 1, "{e}");
            assert_eq!(f[0].key, FieldKey::EOn);
        }
        // Bounds are inclusive: 0.1 ns and 10 µs pass (1e-12 inside, against the rounding
        // of t·6000/6000).
        for t in [T_EQ_MIN * (1.0 + 1e-12), T_EQ_MAX * (1.0 - 1e-12)] {
            assert!(cross_check(&c(vec![field(FieldKey::EOn, t * 6000.0, tp())])).is_empty());
        }
    }

    #[test]
    fn on_state_prefix_and_test_point_mismatch_are_found() {
        let f = cross_check(&c(vec![
            field(FieldKey::IDNom, 30.0, vec![]),
            field(FieldKey::RDsOn25, 4.5, vec![]),
        ]));
        assert_eq!(f[0].key, FieldKey::RDsOn25); // 135 V (45 mΩ with a lost m)
        let f = cross_check(&c(vec![
            field(
                FieldKey::EOn,
                120e-6,
                vec![cnd("VDS", 400.0, "V"), cnd("ID", 15.0, "A")],
            ),
            field(
                FieldKey::EOff,
                35e-6,
                vec![cnd("VDS", 400.0, "V"), cnd("ID", 20.0, "A")],
            ),
        ]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].key, FieldKey::EOff);
        let f = cross_check(&c(vec![
            field(
                FieldKey::EOn,
                120e-6,
                vec![cnd("VDS", 400.0, "V"), cnd("ID", 15.0, "A")],
            ),
            field(FieldKey::ETestCurrent, 20.0, vec![]),
        ]));
        assert_eq!(f[0].key, FieldKey::ETestCurrent);
    }
}
