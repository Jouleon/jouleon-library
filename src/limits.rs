//! Limits of the conducted emission (EMC): quasi-peak and average limit over frequency.
//!
//! An [`EmissionLimit`] maps to `jouleon_core::emc::LimitLine`. Built in are limits that are
//! published in full in a public document. The limits of vehicle standards (e.g. CISPR 25) stand
//! in documents that are sold; a user enters them as an own limit.
//!
//! The levels are for a measurement with an artificial network (LISN) of the type that the
//! standard names. Which class and limit apply to a product is not decided here.

use jouleon_core::emc::{LimitLine, LimitPoint};
use serde::{Deserialize, Serialize};

use crate::LibraryError;

/// Where the values of a limit come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitSource {
    /// Title of the document in which the values were read.
    pub document: String,
    /// Publisher.
    pub publisher: String,
    /// Section, table or page.
    pub section: String,
    /// Web address; empty if there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

/// Limit of the disturbance voltage at a supply terminal, for the range 150 kHz to 30 MHz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmissionLimit {
    /// Unique id, e.g. `cispr11-group1-class-b`.
    pub id: String,
    /// Name of the standard with class, e.g. `CISPR 11, group 1, class B`.
    pub name: String,
    /// Limit for the quasi-peak detector (Hz, dBµV).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quasi_peak: Option<LimitLine>,
    /// Limit for the average detector (Hz, dBµV).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average: Option<LimitLine>,
    /// Inductance in H (finite, > 0) of the artificial network with which the limit is measured,
    /// e.g. 50e-6 at the AC mains; `None` if it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_l: Option<f64>,
    /// What the limit is for, and what to check before using it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Where the values come from. `None` for a limit that a user entered without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<LimitSource>,
}

impl EmissionLimit {
    /// Checks the record: id and name not blank, at least one limit line, valid lines
    /// (`LimitLine::validate`), an average limit not above the quasi-peak limit at its corners, a
    /// source with document, publisher and section if there is one.
    ///
    /// Errors: [`LibraryError::EmptyField`], [`LibraryError::InvalidValue`].
    pub fn validate(&self) -> Result<(), LibraryError> {
        let empty = |field| LibraryError::EmptyField {
            id: self.id.clone(),
            field,
        };
        let invalid = |field, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        let mut texts = vec![("id", &self.id), ("name", &self.name)];
        if let Some(s) = &self.source {
            texts.extend([
                ("source.document", &s.document),
                ("source.publisher", &s.publisher),
                ("source.section", &s.section),
            ]);
        }
        if let Some((field, _)) = texts.iter().find(|(_, t)| t.trim().is_empty()) {
            return Err(empty(field));
        }
        if self.quasi_peak.is_none() && self.average.is_none() {
            return Err(invalid(
                "quasi_peak",
                "a limit needs a quasi-peak or an average line".into(),
            ));
        }
        if let Some(l) = self.network_l.filter(|l| !(l.is_finite() && *l > 0.0)) {
            return Err(invalid(
                "network_l",
                format!("must be finite and > 0 H, got {l}"),
            ));
        }
        for (field, line) in [("quasi_peak", &self.quasi_peak), ("average", &self.average)] {
            if let Some(line) = line {
                line.validate().map_err(|e| invalid(field, e.to_string()))?;
            }
        }
        if let (Some(qp), Some(av)) = (&self.quasi_peak, &self.average) {
            let above = av
                .points
                .iter()
                .find(|p| qp.level_at(p.f).is_some_and(|q| av.level_at(p.f) > Some(q)));
            if let Some(p) = above {
                return Err(invalid(
                    "average",
                    format!("is above the quasi-peak limit at {} Hz", p.f),
                ));
            }
        }
        Ok(())
    }
}

fn line(points: &[(f64, f64)]) -> Option<LimitLine> {
    Some(LimitLine {
        points: points
            .iter()
            .map(|&(f, level)| LimitPoint { f, level })
            .collect(),
    })
}

/// Class A: 79/66 dBµV (quasi-peak/average) up to 500 kHz, 73/60 dBµV above.
fn class_a() -> [Option<LimitLine>; 2] {
    [(79.0, 73.0), (66.0, 60.0)]
        .map(|(low, high)| line(&[(150e3, low), (500e3, low), (500e3, high), (30e6, high)]))
}

/// Class B: 66/56 dBµV falling with lg f to 56/46 dBµV at 500 kHz, constant to 5 MHz, 60/50 dBµV
/// above.
fn class_b() -> [Option<LimitLine>; 2] {
    [66.0, 56.0].map(|l| {
        line(&[
            (150e3, l),
            (500e3, l - 10.0),
            (5e6, l - 10.0),
            (5e6, l - 6.0),
            (30e6, l - 6.0),
        ])
    })
}

/// The built-in limits.
///
/// - CISPR 11 (EN 55011) group 1, classes A and B: industrial, scientific and medical equipment,
///   low-voltage AC mains port. The values were read in an application note, not in the standard.
/// - 47 CFR 15.107 (FCC), classes A and B: the values are part of the public law. They are the
///   same numbers.
///
/// All of them are for the 50 µH/50 Ω network of the AC mains.
pub fn builtin_emission_limits() -> Vec<EmissionLimit> {
    let cispr = |class: &str| LimitSource {
        document: "Conducted emission pre-compliance measurements, V1.2".into(),
        publisher: "Tekbox Digital Solutions".into(),
        section: format!("Conducted emission limits, CISPR 11, class {class}"),
        url: "https://cdn.shopify.com/s/files/1/0094/4878/3972/files/\
              Pre-Compliance_Conducted_Emission_Measurements.pdf"
            .into(),
    };
    let fcc = |paragraph: &str| LimitSource {
        document: "Code of Federal Regulations, Title 47, § 15.107".into(),
        publisher: "Federal Communications Commission (USA)".into(),
        section: format!("paragraph ({paragraph})"),
        url: "https://www.ecfr.gov/current/title-47/section-15.107".into(),
    };
    let make =
        |id: &str, name: &str, [quasi_peak, average]: [_; 2], note: &str, source| EmissionLimit {
            id: id.into(),
            name: name.into(),
            quasi_peak,
            average,
            network_l: Some(50e-6),
            note: note.into(),
            source: Some(source),
        };
    vec![
        make(
            "cispr11-group1-class-a",
            "CISPR 11 (EN 55011), group 1, class A",
            class_a(),
            "Industrial environment, low-voltage AC mains port. Higher limits exist for \
             equipment of high rated power. Check the edition of the standard that applies.",
            cispr("A"),
        ),
        make(
            "cispr11-group1-class-b",
            "CISPR 11 (EN 55011), group 1, class B",
            class_b(),
            "Residential environment, low-voltage AC mains port. Check the edition of the \
             standard that applies.",
            cispr("B"),
        ),
        make(
            "fcc15-class-a",
            "FCC 47 CFR 15.107, class A",
            class_a(),
            "Class A digital devices on the public AC mains, 50 µH/50 Ω network.",
            fcc("b"),
        ),
        make(
            "fcc15-class-b",
            "FCC 47 CFR 15.107, class B",
            class_b(),
            "Equipment on the public AC mains except class A digital devices, 50 µH/50 Ω network.",
            fcc("a"),
        ),
    ]
}

/// The built-in limit with the id `id`.
pub fn find_emission_limit(id: &str) -> Option<EmissionLimit> {
    builtin_emission_limits().into_iter().find(|l| l.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table values of 47 CFR 15.107 (a) and (b): lower limit at the edges of the ranges,
    /// decreasing with the logarithm of the frequency where the table says so.
    #[test]
    fn values_of_the_tables() {
        let level = |id: &str, f: f64| {
            let l = find_emission_limit(id).unwrap();
            [l.quasi_peak, l.average].map(|x| x.unwrap().level_at(f).unwrap())
        };
        for family in ["fcc15", "cispr11-group1"] {
            let a = format!("{family}-class-a");
            for (f, want) in [
                (150e3, [79.0, 66.0]),
                (300e3, [79.0, 66.0]),
                (500e3, [73.0, 60.0]),
                (2e6, [73.0, 60.0]),
                (30e6, [73.0, 60.0]),
            ] {
                assert_eq!(level(&a, f), want, "{a} {f}");
            }
            let b = format!("{family}-class-b");
            for (f, want) in [
                (150e3, [66.0, 56.0]),
                (500e3, [56.0, 46.0]),
                (2e6, [56.0, 46.0]),
                (5e6, [56.0, 46.0]),
                (6e6, [60.0, 50.0]),
                (30e6, [60.0, 50.0]),
            ] {
                assert_eq!(level(&b, f), want, "{b} {f}");
            }
            // 66 − 10·lg(200/150)/lg(500/150) = 63.6 dBµV at 200 kHz.
            assert!((level(&b, 200e3)[0] - 63.611).abs() < 1e-3);
        }
    }

    #[test]
    fn built_in_limits_are_valid_and_name_their_source() {
        let all = builtin_emission_limits();
        for (k, l) in all.iter().enumerate() {
            l.validate().unwrap();
            assert!(l.source.is_some());
            assert!(all[..k].iter().all(|o| o.id != l.id));
            let json = serde_json::to_string(l).unwrap();
            assert_eq!(&serde_json::from_str::<EmissionLimit>(&json).unwrap(), l);
        }
        assert!(find_emission_limit("nothing").is_none());
    }

    #[test]
    fn bad_records_are_errors() {
        let good = find_emission_limit("cispr11-group1-class-b").unwrap();
        let with = |change: &dyn Fn(&mut EmissionLimit)| {
            let mut l = good.clone();
            change(&mut l);
            l.validate().unwrap_err()
        };
        assert!(matches!(
            with(&|l| l.name = " ".into()),
            LibraryError::EmptyField { field: "name", .. }
        ));
        assert!(matches!(
            with(&|l| l.source.as_mut().unwrap().section.clear()),
            LibraryError::EmptyField {
                field: "source.section",
                ..
            }
        ));
        with(&|l| (l.quasi_peak, l.average) = (None, None));
        with(&|l| l.average.as_mut().unwrap().points[0].f = f64::NAN);
        with(&|l| l.network_l = Some(0.0));
        // Exchanged detectors.
        with(&|l| std::mem::swap(&mut l.quasi_peak, &mut l.average));
        // One line alone is enough.
        let mut l = good.clone();
        l.average = None;
        l.source = None;
        l.validate().unwrap();
    }
}
