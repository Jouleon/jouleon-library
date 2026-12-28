//! Limits of the radiated emission (EMC): field strength over the frequency at an antenna distance.
//!
//! A [`RadiatedLimit`] belongs to one distance and one kind of site
//! (`jouleon_core::emc::radiated::AntennaSetup`) and is compared only there: near the equipment the field does
//! not follow 1/r. Built in are limits that are published in a public document. The limits of
//! CISPR 25 stand in a document that is sold; a user enters them as an own limit.
//!
//! Which class and limit apply to a product is not decided here.

use jouleon_core::emc::radiated::AntennaSetup;
use jouleon_core::emc::{LimitLine, LimitPoint};
use serde::{Deserialize, Serialize};

use crate::{LibraryError, LimitSource};

/// Limit of the field strength at an antenna distance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadiatedLimit {
    /// Unique id, e.g. `cispr11-group1-class-b-10m`.
    pub id: String,
    /// Name of the standard with class and distance, e.g. `CISPR 11, group 1, class B, 10 m`.
    pub name: String,
    /// Distance and kind of the measurement.
    pub setup: AntennaSetup,
    /// Limit for the quasi-peak detector (Hz, dBµV/m).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quasi_peak: Option<LimitLine>,
    /// Limit for the average detector (Hz, dBµV/m).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average: Option<LimitLine>,
    /// What the limit is for, and what to check before using it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Where the values come from. `None` for a limit that a user entered without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<LimitSource>,
}

impl RadiatedLimit {
    /// Checks the record: id and name not blank, a valid distance, at least one limit line, valid
    /// lines (`LimitLine::validate`), an average limit not above the quasi-peak limit at its corners, a source with
    /// document, publisher and section if there is one.
    ///
    /// Errors: [`LibraryError::EmptyField`], [`LibraryError::InvalidValue`].
    pub fn validate(&self) -> Result<(), LibraryError> {
        let invalid = |field, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        self.setup
            .validate()
            .map_err(|e| invalid("setup", e.to_string()))?;
        // The other checks are those of a limit of the conducted emission.
        crate::EmissionLimit {
            id: self.id.clone(),
            name: self.name.clone(),
            quasi_peak: self.quasi_peak.clone(),
            average: self.average.clone(),
            network_l: None,
            note: String::new(),
            source: self.source.clone(),
        }
        .validate()
    }
}

/// Steps at the frequencies between `levels` (from Hz, dBµV/m) up to `end` in Hz.
fn steps(levels: &[(f64, f64)], end: f64) -> Option<LimitLine> {
    let mut points = Vec::new();
    for (k, &(f, level)) in levels.iter().enumerate() {
        let to = levels.get(k + 1).map_or(end, |next| next.0);
        points.extend([LimitPoint { f, level }, LimitPoint { f: to, level }]);
    }
    Some(LimitLine { points })
}

/// The built-in limits:
///
/// - UN Regulation No. 10, electronic sub-assemblies of vehicles, 1 m: the values are part of the public
///   regulation, the same in the 05 and the 06 series of amendments.
/// - 47 CFR 15.109 (FCC), class B at 3 m and class A at 10 m: public law, in µV/m.
/// - CISPR 11 (EN 55011) group 1, classes A and B at 3 m and 10 m. The values were read in an
///   application note, not in the standard.
pub fn builtin_radiated_limits() -> Vec<RadiatedLimit> {
    let (bench, site_3, site_10) = (
        AntennaSetup::BENCH_1_M,
        AntennaSetup::SITE_3_M,
        AntennaSetup::SITE_10_M,
    );
    // 6.5.2.1 and 6.6.2.1: 62 to 52 and 52 to 63 dBµV/m with lg f, narrowband 10 dB less.
    let r10 = |less: f64| {
        let corners = [(30e6, 62.0), (75e6, 52.0), (400e6, 63.0), (1e9, 63.0)];
        Some(LimitLine {
            points: corners
                .map(|(f, l)| LimitPoint { f, level: l - less })
                .to_vec(),
        })
    };
    let fcc = |values: [f64; 3]| {
        let level = |e: f64| 20.0 * e.log10();
        steps(
            &[
                (30e6, level(values[0])),
                (88e6, level(values[1])),
                (216e6, level(values[2])),
            ],
            960e6,
        )
    };
    let fcc_source = |paragraph: &str| LimitSource {
        document: "Code of Federal Regulations, Title 47, § 15.109".into(),
        publisher: "Federal Communications Commission (USA)".into(),
        section: format!("paragraph ({paragraph})"),
        url: "https://www.ecfr.gov/current/title-47/section-15.109".into(),
    };
    let make = |id: &str, name: &str, setup, quasi_peak, note: &str, source| RadiatedLimit {
        id: id.into(),
        name: name.into(),
        setup,
        quasi_peak,
        average: None,
        note: note.into(),
        source: Some(source),
    };
    let cispr = |class: &str, setup: AntennaSetup, low: f64| {
        let upper = class.to_uppercase();
        let d = setup.distance;
        make(
            &format!("cispr11-group1-class-{class}-{d}m"),
            &format!("CISPR 11 (EN 55011), group 1, class {upper}, {d} m"),
            setup,
            steps(&[(30e6, low), (230e6, low + 7.0)], 1e9),
            "Measured on a test site. Other limits can apply to equipment of high rated power, and 3 m \
             is allowed for small equipment only. Check the edition of the standard that applies.",
            LimitSource {
                document: "Application note on EMI standards".into(),
                publisher: "Advanced Energy".into(),
                section: format!(
                    "Radiated disturbances, EN 55011 group 1, class {upper}, pages 4 and 5"
                ),
                url: "https://www.advancedenergy.com/getmedia/\
                      13c82758-cf58-45bc-988f-7740ed8357c8/an_emi_standards.pdf"
                    .into(),
            },
        )
    };
    vec![
        RadiatedLimit {
            average: r10(10.0),
            ..make(
                "un-r10-component-1m",
                "UN Regulation No. 10, electronic sub-assembly, 1 m",
                bench,
                r10(0.0),
                "Components of vehicles on a bench with a ground plane (CISPR 25). The quasi-peak \
                 line is the limit for broadband, the average line that for narrowband emission. \
                 Vehicle manufacturers usually ask for lower limits.",
                LimitSource {
                    document:
                        "UN Regulation No. 10, Electromagnetic compatibility, 05 series of amendments \
                         (the 06 series has the same values)"
                            .into(),
                    publisher: "United Nations Economic Commission for Europe".into(),
                    section: "paragraphs 6.5.2.1 and 6.6.2.1".into(),
                    url: "https://eur-lex.europa.eu/eli/reg/2017/260/oj".into(),
                },
            )
        },
        cispr("a", site_3, 50.0),
        cispr("b", site_3, 40.0),
        cispr("a", site_10, 40.0),
        cispr("b", site_10, 30.0),
        make(
            "fcc15-class-b-3m",
            "FCC 47 CFR 15.109, class B, 3 m",
            site_3,
            fcc([100.0, 150.0, 200.0]),
            "Unintentional radiators except class A digital devices.",
            fcc_source("a"),
        ),
        make(
            "fcc15-class-a-10m",
            "FCC 47 CFR 15.109, class A, 10 m",
            site_10,
            fcc([90.0, 150.0, 210.0]),
            "Class A digital devices.",
            fcc_source("b"),
        ),
    ]
}

/// The built-in limit with the id `id`.
pub fn find_radiated_limit(id: &str) -> Option<RadiatedLimit> {
    builtin_radiated_limits().into_iter().find(|l| l.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(id: &str, f: f64) -> f64 {
        let l = find_radiated_limit(id).unwrap();
        l.quasi_peak.unwrap().level_at(f).unwrap()
    }

    /// Table values; the lower one applies at a step.
    #[test]
    fn values_of_the_tables() {
        for (id, low, high) in [
            ("cispr11-group1-class-a-3m", 50.0, 57.0),
            ("cispr11-group1-class-b-3m", 40.0, 47.0),
            ("cispr11-group1-class-a-10m", 40.0, 47.0),
            ("cispr11-group1-class-b-10m", 30.0, 37.0),
        ] {
            for f in [30e6, 100e6, 230e6] {
                assert_eq!(level(id, f), low, "{id} {f}");
            }
            for f in [231e6, 1e9] {
                assert_eq!(level(id, f), high, "{id} {f}");
            }
        }
        // 100, 150 and 200 µV/m; 90, 150 and 210 µV/m.
        for (id, want) in [
            ("fcc15-class-b-3m", [40.0, 43.52, 46.02]),
            ("fcc15-class-a-10m", [39.08, 43.52, 46.44]),
        ] {
            for (f, want) in [50e6, 100e6, 500e6].into_iter().zip(want) {
                assert!((level(id, f) - want).abs() < 0.01, "{id} {f}");
            }
        }
    }

    /// The formulas of the regulation: 62 − 25.13·lg(F/30) and 52 + 15.13·lg(F/75), F in MHz.
    #[test]
    fn formulas_of_regulation_10() {
        let l = find_radiated_limit("un-r10-component-1m").unwrap();
        for (f, want) in [
            (30.0, 62.0),
            (50.0, 62.0 - 25.13 * (50.0f64 / 30.0).log10()),
            (75.0, 52.0),
            (200.0, 52.0 + 15.13 * (200.0f64 / 75.0).log10()),
            (400.0, 63.0),
            (900.0, 63.0),
        ] {
            let at = |line: &Option<LimitLine>| line.as_ref().unwrap().level_at(f * 1e6).unwrap();
            assert!((at(&l.quasi_peak) - want).abs() < 0.01, "{f}");
            assert!((at(&l.average) - want + 10.0).abs() < 0.01, "{f}");
        }
    }

    #[test]
    fn built_in_limits_are_valid_and_name_their_source() {
        let all = builtin_radiated_limits();
        for (k, l) in all.iter().enumerate() {
            l.validate().unwrap();
            assert!(l.source.is_some());
            assert!(all[..k].iter().all(|o| o.id != l.id));
            let json = serde_json::to_string(l).unwrap();
            assert_eq!(&serde_json::from_str::<RadiatedLimit>(&json).unwrap(), l);
            // Every distance of the estimate has its limits.
            assert!([1.0, 3.0, 10.0].contains(&l.setup.distance));
        }
        assert!(find_radiated_limit("nothing").is_none());
    }

    #[test]
    fn bad_records_are_errors() {
        let good = find_radiated_limit("un-r10-component-1m").unwrap();
        let with = |change: &dyn Fn(&mut RadiatedLimit)| {
            let mut l = good.clone();
            change(&mut l);
            l.validate().unwrap_err()
        };
        assert!(matches!(
            with(&|l| l.setup.distance = f64::NAN),
            LibraryError::InvalidValue { field: "setup", .. }
        ));
        with(&|l| l.name = " ".into());
        with(&|l| (l.quasi_peak, l.average) = (None, None));
        with(&|l| std::mem::swap(&mut l.quasi_peak, &mut l.average));
    }
}
