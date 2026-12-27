//! Records for the design of EMC filters: core materials of common-mode chokes and IGBTs with real
//! switching edges.
//!
//! A [`ChokeMaterial`] holds the complex permeability over the frequency, which a power material
//! ([`crate::MagneticMaterial`]) does not need. A [`DetailedIgbt`] is for an IGBT what a
//! [`DetailedMosfet`] is for a MOSFET. The models are in `jouleon-core`; here is data only.
//!
//! Built in are generic examples with illustrative values that do not come from any datasheet.
//! A user enters the curve of a real core from its datasheet.

use jouleon_core::circuit::detailed::{CapacitancePoint, IgbtModel, Package, RecoveryPoint};
use jouleon_core::emc::{check_permeability, PermeabilityPoint};
use jouleon_core::losses::BsatPoint;
use serde::{Deserialize, Serialize};

use crate::{
    builtin_example_source, validate_provenance, BodyDiode, DetailedMosfet, LibraryError, Source,
    TransferPoint,
};

/// Core material of a common-mode choke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChokeMaterial {
    /// Unique id, e.g. `"example-mnzn-10000"`.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Complex relative permeability (series form µ', µ'', dimensionless) over the frequency in Hz,
    /// for a small flux density.
    pub permeability: Vec<PermeabilityPoint>,
    /// Saturation flux density in T over the core temperature in °C (ascending, at least one point).
    pub b_sat: Vec<BsatPoint>,
    /// Where the values come from. Required; there is no default.
    pub source: Source,
}

impl ChokeMaterial {
    /// Checks the provenance ([`crate::Switch::validate`]), the permeability curve
    /// ([`check_permeability`]) and the saturation table: finite values > 0 T, temperatures
    /// ascending.
    ///
    /// Errors: those of the provenance and [`LibraryError::InvalidValue`].
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        let bad = |field, message| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        check_permeability(&self.permeability).map_err(|e| bad("permeability", e.to_string()))?;
        let ok = |p: &BsatPoint| p.t.is_finite() && p.b_sat.is_finite() && p.b_sat > 0.0;
        if self.b_sat.is_empty()
            || !self.b_sat.iter().all(ok)
            || !self.b_sat.windows(2).all(|w| w[0].t < w[1].t)
        {
            return Err(bad(
                "b_sat",
                "needs points with ascending temperatures in °C and values > 0 T".into(),
            ));
        }
        Ok(())
    }
}

/// Points of the example curves per decade (count).
const PER_DECADE: i32 = 10;

/// `x` (> 0) rounded to four significant digits.
fn digits(x: f64) -> f64 {
    let scale = 10f64.powi(3 - x.log10().floor() as i32);
    (x * scale).round() / scale
}

/// Example curve of a relaxation µ = µ_i/(1 + j·f/f_r) from 10 kHz to 100 MHz, rounded to
/// four digits.
fn relaxation(mu_i: f64, f_r: f64) -> Vec<PermeabilityPoint> {
    (0..=4 * PER_DECADE)
        .map(|k| {
            let f = (1e4 * 10f64.powf(f64::from(k) / f64::from(PER_DECADE))).round();
            let x = f / f_r;
            let mu_re = mu_i / (1.0 + x * x);
            PermeabilityPoint {
                f,
                mu_re: digits(mu_re),
                mu_im: digits(mu_re * x),
            }
        })
        .collect()
}

/// The built-in choke materials: generic examples with invented round values.
///
/// - `example-mnzn-5000`: µ_i = 5000, relaxation at 1 MHz, B_sat = 0.40 T at 25 °C and 0.25 T at
///   100 °C;
/// - `example-mnzn-10000`: µ_i = 10000, relaxation at 300 kHz, B_sat = 0.38 T and 0.20 T;
/// - `example-nizn-800`: µ_i = 800, relaxation at 10 MHz, B_sat = 0.35 T and 0.25 T.
pub fn builtin_choke_materials() -> Vec<ChokeMaterial> {
    [
        ("example-mnzn-5000", "MnZn ferrite", 5000.0, 1e6, 0.40, 0.25),
        (
            "example-mnzn-10000",
            "MnZn ferrite of high permeability",
            10000.0,
            300e3,
            0.38,
            0.20,
        ),
        ("example-nizn-800", "NiZn ferrite", 800.0, 10e6, 0.35, 0.25),
    ]
    .map(|(id, name, mu_i, f_r, cold, hot)| ChokeMaterial {
        id: id.into(),
        description: format!(
            "Generic {name}, µ_i = {mu_i}, for common-mode chokes (example values, not a real \
             material)"
        ),
        permeability: relaxation(mu_i, f_r),
        b_sat: vec![
            BsatPoint {
                t: 25.0,
                b_sat: cold,
            },
            BsatPoint {
                t: 100.0,
                b_sat: hot,
            },
        ],
        source: builtin_example_source(),
    })
    .into()
}

/// The built-in choke material called `id`.
pub fn find_choke_material(id: &str) -> Option<ChokeMaterial> {
    builtin_choke_materials().into_iter().find(|m| m.id == id)
}

fn default_alpha() -> f64 {
    2.0
}

/// Datasheet values of an IGBT with its antiparallel diode for real switching edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailedIgbt {
    /// Unique id, e.g. `"example-detailed-igbt-1200v"`.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Maximum collector-emitter voltage in V (> 0).
    pub v_ces: f64,
    /// Two points of the transfer characteristic at 25 °C in saturation (gate-emitter voltage in V,
    /// collector current in A), both values rising. Take them around the load current.
    pub transfer: [TransferPoint; 2],
    /// Exponent α of the transfer characteristic (dimensionless, 1 ≤ α ≤ 2).
    #[serde(default = "default_alpha")]
    pub alpha: f64,
    /// Temperature coefficient of the gate threshold voltage in V/K (usually < 0).
    #[serde(default)]
    pub v_th_tc: f64,
    /// Exponent of the fall of the transfer coefficient with the temperature (dimensionless,
    /// `MosfetModel::mobility_exp`).
    #[serde(default)]
    pub mobility_exp: f64,
    /// Gate voltage at which `v_ce0` and `r_ce_25` hold, in V.
    pub v_ge_on: f64,
    /// Threshold voltage V_CE0 of the output characteristic at 25 °C in V (> 0).
    pub v_ce0: f64,
    /// Temperature coefficient of V_CE0 in V/K.
    #[serde(default)]
    pub v_ce0_tc: f64,
    /// Slope resistance r_CE of the output characteristic at 25 °C in Ω (> 0).
    pub r_ce_25: f64,
    /// Relative temperature coefficient of r_CE in 1/K.
    #[serde(default)]
    pub r_ce_tc: f64,
    /// Rows of the capacitance figure (V in V, C in F): C_ies, C_oes, C_res as `c_iss`, `c_oss`,
    /// `c_rss`; voltages strictly increasing.
    pub capacitances: Vec<CapacitancePoint>,
    /// Internal gate resistance in Ω (≥ 0).
    pub r_g_int: f64,
    /// Part of the current that flows on as tail current (dimensionless, 0 ≤ κ < 1), from the
    /// turn-off waveform.
    pub tail_fraction: f64,
    /// Time constant of the tail current in s (> 0).
    pub tail_tau: f64,
    /// Antiparallel diode; `None`: an IGBT without a diode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diode: Option<BodyDiode>,
    /// Stray inductances of the package in H (`l_d`: collector, `l_s`: emitter).
    #[serde(default)]
    pub package: Package,
    /// Where the values come from. Required; there is no default.
    pub source: Source,
}

impl DetailedIgbt {
    /// Provenance rules of every record (see [`crate::Switch::validate`]) and the ranges stated
    /// on the fields ([`LibraryError::InvalidValue`]).
    pub fn validate(&self) -> Result<(), LibraryError> {
        self.model().map(|_| ())
    }

    /// The device model of `jouleon-core`; the record is validated first.
    pub fn model(&self) -> Result<IgbtModel, LibraryError> {
        // Channel, capacitances and diode follow the rules of the MOSFET record.
        let mut mos = DetailedMosfet {
            id: self.id.clone(),
            description: self.description.clone(),
            v_ds_max: self.v_ces,
            transfer: self.transfer,
            alpha: self.alpha,
            v_th_tc: self.v_th_tc,
            mobility_exp: self.mobility_exp,
            lambda: 0.0,
            dibl: 0.0,
            v_gs_on: self.v_ge_on,
            r_ds_on_25: self.r_ce_25,
            r_ds_on_tc: self.r_ce_tc,
            capacitances: self.capacitances.clone(),
            r_g_int: self.r_g_int,
            body: self.diode,
            package: self.package,
            source: self.source.clone(),
        }
        .model()?;
        let diode = mos.body.take();
        let mut m = IgbtModel::new(mos, self.v_ce0, self.tail_fraction, self.tail_tau);
        m.v_ce0_tc = self.v_ce0_tc;
        m.diode = diode;
        m.validate().map_err(|e| LibraryError::InvalidValue {
            id: self.id.clone(),
            field: "model",
            message: e.to_string(),
        })?;
        Ok(m)
    }
}

/// The built-in detailed IGBTs: one generic example with round, invented values.
pub fn builtin_detailed_igbts() -> Vec<DetailedIgbt> {
    let c = |v_ds: f64, c_iss: f64, c_oss: f64, c_rss: f64| CapacitancePoint {
        v_ds,
        // Divided, not multiplied: gives the float closest to the decimal number.
        c_iss: c_iss / 1e12,
        c_oss: c_oss / 1e12,
        c_rss: c_rss / 1e12,
    };
    vec![DetailedIgbt {
        id: "example-detailed-igbt-1200v".into(),
        description: "Generic 1200 V, 40 A IGBT with diode and detailed edges (example values)"
            .into(),
        v_ces: 1200.0,
        transfer: [
            TransferPoint {
                v_gs: 8.0,
                i_d: 20.0,
            },
            TransferPoint {
                v_gs: 10.0,
                i_d: 80.0,
            },
        ],
        alpha: 1.8,
        v_th_tc: -0.008,
        mobility_exp: 0.5,
        v_ge_on: 15.0,
        v_ce0: 0.9,
        v_ce0_tc: -0.001,
        r_ce_25: 0.020,
        r_ce_tc: 0.004,
        capacitances: vec![
            c(0.0, 4000.0, 1500.0, 700.0),
            c(10.0, 3500.0, 500.0, 200.0),
            c(100.0, 3350.0, 200.0, 60.0),
            c(800.0, 3330.0, 130.0, 40.0),
        ],
        r_g_int: 2.0,
        tail_fraction: 0.2,
        tail_tau: 200e-9,
        diode: Some(BodyDiode {
            v_f0: 1.3,
            v_f0_tc: -0.002,
            r_f: 0.015,
            r_f_tc: 0.0,
            recovery: Some(RecoveryPoint {
                i_f: 40.0,
                di_dt: 1e9,
                q_rr: 2e-6,
                i_rm: 30.0,
            }),
        }),
        package: Package {
            l_d: 5e-9,
            l_s: 7e-9,
            l_g: 7e-9,
            kelvin_source: false,
        },
        source: builtin_example_source(),
    }]
}

/// The built-in detailed IGBT called `id`.
pub fn find_detailed_igbt(id: &str) -> Option<DetailedIgbt> {
    builtin_detailed_igbts().into_iter().find(|d| d.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jouleon_core::emc::{permeability_at, CommonModeChoke};

    #[test]
    fn choke_materials_are_valid_and_follow_the_relaxation() {
        for m in builtin_choke_materials() {
            m.validate().unwrap();
            let text = serde_json::to_string(&m).unwrap();
            assert_eq!(serde_json::from_str::<ChokeMaterial>(&text).unwrap(), m);
        }
        // At the relaxation frequency µ' = µ'' = µ_i/2.
        let m = find_choke_material("example-mnzn-5000").unwrap();
        let mu = permeability_at(&m.permeability, 1e6);
        assert_eq!((mu.re, mu.im), (2500.0, -2500.0));
        // A network of R, L and C exists for each.
        for m in builtin_choke_materials() {
            let mut c = CommonModeChoke::from_data_sheet(1e-3, 10e-6, 0.01).unwrap();
            c.permeability = m.permeability;
            let e = c.network().unwrap().error_max;
            assert!(e < 0.02, "{}: {e}", m.id);
        }
    }

    #[test]
    fn a_wrong_choke_material_names_its_field() {
        type Change = fn(&mut ChokeMaterial);
        let cases: [(&str, Change); 5] = [
            ("permeability", |m| m.permeability.clear()),
            ("permeability", |m| m.permeability[1].mu_im = -1.0),
            ("b_sat", |m| m.b_sat.clear()),
            ("b_sat", |m| m.b_sat.reverse()),
            ("b_sat", |m| m.b_sat[0].b_sat = 0.0),
        ];
        for (want, change) in cases {
            let mut m = find_choke_material("example-mnzn-5000").unwrap();
            change(&mut m);
            match m.validate() {
                Err(LibraryError::InvalidValue { field, .. }) => assert_eq!(field, want),
                r => panic!("{want}: {r:?}"),
            }
        }
    }

    /// The model meets the values of the record.
    #[test]
    fn igbt_model_meets_its_record() {
        let d = find_detailed_igbt("example-detailed-igbt-1200v").unwrap();
        let m = d.model().unwrap();
        for p in d.transfer {
            let i = m.collector_current(p.v_gs, 600.0, 25.0).unwrap();
            assert!((i / p.i_d - 1.0).abs() < 1e-2, "{i} A at {} V", p.v_gs);
        }
        // Output characteristic: V_CE0 + r_CE·I at 20 A.
        let v = d.v_ce0 + 20.0 * d.r_ce_25;
        let i = m.collector_current(d.v_ge_on, v, 25.0).unwrap();
        assert!((i / 20.0 - 1.0).abs() < 0.03, "{i} A at {v} V");
        assert!((m.mos.c_gd.c(100.0).unwrap() - 60e-12).abs() < 1e-18);
        let text = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<DetailedIgbt>(&text).unwrap(), d);
    }

    #[test]
    fn wrong_igbt_values_name_their_field() {
        type Change = fn(&mut DetailedIgbt);
        let cases: [(&str, Change); 5] = [
            ("v_ds_max", |d| d.v_ces = 0.0),
            ("transfer", |d| d.transfer.swap(0, 1)),
            ("model", |d| d.v_ce0 = 0.0),
            ("model", |d| d.tail_fraction = 1.0),
            ("model", |d| d.tail_tau = 0.0),
        ];
        for (want, change) in cases {
            let mut d = find_detailed_igbt("example-detailed-igbt-1200v").unwrap();
            change(&mut d);
            match d.validate() {
                Err(LibraryError::InvalidValue { field, .. }) => assert_eq!(field, want),
                r => panic!("{want}: {r:?}"),
            }
        }
    }
}
