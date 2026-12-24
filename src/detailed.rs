//! Datasheet values of a MOSFET for the detailed switching model
//! (`jouleon_core::circuit::detailed`): transfer characteristic, capacitances, gate resistance,
//! body diode and package, with their provenance.
//!
//! A [`crate::Switch`] has what the loss calculation with ideal switches needs. A
//! [`DetailedMosfet`] has what a real switching edge needs; it is a record of its own, because
//! most parts of a library have no such data. The mapping to the model is
//! [`DetailedMosfet::model`]; the physics lives in `jouleon-core`.
//!
//! The built-in library holds one generic device, `example-detailed-sic-1200v`, with
//! illustrative values that do not come from any datasheet, and a few real parts.

use jouleon_core::circuit::detailed::{
    transfer_from_points, CapacitanceCurve, CapacitancePoint, DiodeModel, MosfetModel, Package,
    Recovery, RecoveryPoint,
};
use serde::{Deserialize, Serialize};

use crate::{builtin_example_source, validate_provenance, LibraryError, Source};

/// Width of the rounded corner at the threshold voltage of the channel in V (numerical, not a
/// datasheet value).
const CHANNEL_CORNER: f64 = 0.1;

/// Width of the rounded corner of the body diode in V (numerical, not a datasheet value).
const DIODE_CORNER: f64 = 0.05;

/// One point of the transfer characteristic at 25 °C.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransferPoint {
    /// Gate-source voltage in V.
    pub v_gs: f64,
    /// Drain current in A (> 0).
    pub i_d: f64,
}

/// Body diode at the gate voltage of the off state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BodyDiode {
    /// Threshold voltage V_F0 at 25 °C in V (≥ 0): the straight part of the forward
    /// characteristic extrapolated to 0 A.
    pub v_f0: f64,
    /// Absolute temperature coefficient of V_F0 in V/K (usually < 0).
    #[serde(default)]
    pub v_f0_tc: f64,
    /// Slope resistance at 25 °C in Ω (> 0).
    pub r_f: f64,
    /// Relative temperature coefficient of the slope resistance in 1/K.
    #[serde(default)]
    pub r_f_tc: f64,
    /// Reverse-recovery test point without the charge of the output capacitance; `None`: no
    /// recovery. The model has no temperature dependence of the recovery: take the point at the
    /// junction temperature of interest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<RecoveryPoint>,
}

fn default_alpha() -> f64 {
    2.0
}

/// Datasheet values of a MOSFET (or GaN HEMT without body diode) for real switching edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailedMosfet {
    /// Unique id, e.g. `"example-detailed-sic-1200v"`.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Maximum drain-source voltage in V (> 0).
    pub v_ds_max: f64,
    /// Two points of the transfer characteristic at 25 °C in saturation, both values rising.
    /// Take them around the load current.
    pub transfer: [TransferPoint; 2],
    /// Exponent α of the transfer characteristic (dimensionless, 1 ≤ α ≤ 2).
    #[serde(default = "default_alpha")]
    pub alpha: f64,
    /// Temperature coefficient of the threshold voltage in V/K (usually < 0).
    #[serde(default)]
    pub v_th_tc: f64,
    /// Exponent of the fall of the transfer coefficient with the temperature
    /// (`MosfetModel::mobility_exp`, dimensionless).
    #[serde(default)]
    pub mobility_exp: f64,
    /// Channel-length modulation in 1/V (≥ 0). The transfer points are taken as measured at a
    /// small V_DS: with λ > 0 the current at their V_DS comes out larger by the factor
    /// 1 + λ·V_DS.
    #[serde(default)]
    pub lambda: f64,
    /// Fall of the threshold voltage per volt of V_DS in V/V (≥ 0, `MosfetModel::dibl`). A
    /// datasheet does not give it: leave it 0 or fit it to E_off.
    #[serde(default)]
    pub dibl: f64,
    /// Gate voltage at which R_DS(on) is given, in V.
    pub v_gs_on: f64,
    /// R_DS(on) at 25 °C in Ω (> 0).
    pub r_ds_on_25: f64,
    /// Relative temperature coefficient of R_DS(on) in 1/K.
    pub r_ds_on_tc: f64,
    /// Rows of the capacitance figure (V in V, C in F), V_DS strictly increasing.
    pub capacitances: Vec<CapacitancePoint>,
    /// Internal gate resistance in Ω (≥ 0).
    pub r_g_int: f64,
    /// Body diode; `None` for a GaN HEMT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyDiode>,
    /// Stray inductances of the package in H.
    #[serde(default)]
    pub package: Package,
    /// Where the values come from. Required; there is no default.
    pub source: Source,
}

impl DetailedMosfet {
    /// Provenance rules of every record (see [`crate::Switch::validate`]) and the ranges stated
    /// on the fields ([`LibraryError::InvalidValue`]).
    pub fn validate(&self) -> Result<(), LibraryError> {
        self.model().map(|_| ())
    }

    /// The device model of `jouleon-core`; the record is validated first.
    pub fn model(&self) -> Result<MosfetModel, LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        let bad = |field: &'static str, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        if !(self.v_ds_max.is_finite() && self.v_ds_max > 0.0) {
            return Err(bad(
                "v_ds_max",
                format!("must be finite and > 0 V, got {}", self.v_ds_max),
            ));
        }
        let [p1, p2] = self.transfer.map(|p| (p.v_gs, p.i_d));
        let (v_th, k) =
            transfer_from_points(self.alpha, p1, p2).map_err(|e| bad("transfer", e.to_string()))?;
        let body = match &self.body {
            None => None,
            Some(b) => Some(DiodeModel {
                v_f0: b.v_f0,
                v_f0_tc: b.v_f0_tc,
                r_f: b.r_f,
                r_f_tc: b.r_f_tc,
                v_smooth: DIODE_CORNER,
                c_j: None,
                recovery: b
                    .recovery
                    .as_ref()
                    .map(Recovery::from_datasheet)
                    .transpose()
                    .map_err(|e| bad("body.recovery", e.to_string()))?,
            }),
        };
        // The capacitances are set from the rows below.
        let mut m = MosfetModel {
            v_th,
            v_th_tc: self.v_th_tc,
            k,
            alpha: self.alpha,
            mobility_exp: self.mobility_exp,
            lambda: self.lambda,
            dibl: self.dibl,
            v_smooth: CHANNEL_CORNER,
            v_gs_on: self.v_gs_on,
            r_ds_on_25: self.r_ds_on_25,
            r_ds_on_tc: self.r_ds_on_tc,
            c_gs: 0.0,
            c_gd: CapacitanceCurve { points: vec![] },
            c_ds: CapacitanceCurve { points: vec![] },
            r_g_int: self.r_g_int,
            body,
        };
        m.set_datasheet_capacitances(&self.capacitances)
            .map_err(|e| bad("capacitances", e.to_string()))?;
        // Also builds the channel: the gate voltage of R_DS(on) must be above the threshold.
        m.validate()
            .and_then(|()| m.channel_current(self.v_gs_on, 1.0, 25.0))
            .map_err(|e| bad("model", e.to_string()))?;
        self.package
            .validate()
            .map_err(|e| bad("package", e.to_string()))?;
        Ok(m)
    }
}

/// The built-in detailed devices: one generic example with round, invented values.
pub fn builtin_detailed_mosfets() -> Vec<DetailedMosfet> {
    let c = |v_ds: f64, c_iss: f64, c_oss: f64, c_rss: f64| CapacitancePoint {
        v_ds,
        // Divided, not multiplied: gives the float closest to the decimal number.
        c_iss: c_iss / 1e12,
        c_oss: c_oss / 1e12,
        c_rss: c_rss / 1e12,
    };
    let mut v = vec![DetailedMosfet {
        id: "example-detailed-sic-1200v".into(),
        description: "Generic 1200 V, 40 mΩ SiC MOSFET with detailed edges (example values)".into(),
        v_ds_max: 1200.0,
        transfer: [
            TransferPoint {
                v_gs: 8.0,
                i_d: 35.0,
            },
            TransferPoint {
                v_gs: 11.0,
                i_d: 105.0,
            },
        ],
        alpha: 1.6,
        v_th_tc: -0.008,
        mobility_exp: 0.5,
        lambda: 0.0,
        dibl: 0.0,
        v_gs_on: 15.0,
        r_ds_on_25: 0.040,
        r_ds_on_tc: 0.005,
        capacitances: vec![
            c(0.0, 2400.0, 1900.0, 400.0),
            c(10.0, 2100.0, 900.0, 100.0),
            c(50.0, 2025.0, 350.0, 25.0),
            c(200.0, 2015.0, 160.0, 15.0),
            c(800.0, 2010.0, 90.0, 10.0),
        ],
        r_g_int: 2.0,
        body: Some(BodyDiode {
            v_f0: 2.5,
            v_f0_tc: -0.002,
            r_f: 0.02,
            r_f_tc: 0.0,
            recovery: Some(RecoveryPoint {
                i_f: 30.0,
                di_dt: 2e9,
                q_rr: 100e-9,
                i_rm: 12.0,
            }),
        }),
        package: Package {
            l_d: 3e-9,
            l_s: 5e-9,
            l_g: 5e-9,
            kelvin_source: true,
        },
        source: builtin_example_source(),
    }];
    v.extend(crate::parts::detailed());
    v
}

/// The built-in detailed device called `id`.
pub fn find_detailed_mosfet(id: &str) -> Option<DetailedMosfet> {
    builtin_detailed_mosfets().into_iter().find(|d| d.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> DetailedMosfet {
        find_detailed_mosfet("example-detailed-sic-1200v").unwrap()
    }

    /// The model meets the datasheet values it was made from.
    #[test]
    fn model_meets_the_datasheet_values() {
        let d = example();
        let m = d.model().unwrap();
        // The transfer points in saturation (400 V; λ = 0, no DIBL).
        for p in d.transfer {
            let i = m.channel_current(p.v_gs, 400.0, 25.0).unwrap();
            assert!((i / p.i_d - 1.0).abs() < 1e-2, "{i} A at {} V", p.v_gs);
        }
        // R_DS(on) at a small current.
        let (v, _) = m.static_v_ds(1.0, d.v_gs_on, 25.0).unwrap();
        assert!((v / d.r_ds_on_25 - 1.0).abs() < 1e-2, "{v} V at 1 A");
        // C_GS = C_iss − C_rss of the last row, C_GD = C_rss, C_DS = C_oss − C_rss.
        assert!((m.c_gs - 2e-9).abs() < 1e-15);
        assert!((m.c_gd.c(50.0).unwrap() - 25e-12).abs() < 1e-18);
        assert!((m.c_ds.c(200.0).unwrap() - 145e-12).abs() < 1e-18);
    }

    #[test]
    fn json_round_trip_and_defaults() {
        let d = example();
        let text = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<DetailedMosfet>(&text).unwrap(), d);
        // The fields a datasheet does not give may be missing.
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let o = v.as_object_mut().unwrap();
        for k in [
            "alpha",
            "v_th_tc",
            "mobility_exp",
            "lambda",
            "dibl",
            "body",
            "package",
        ] {
            o.remove(k).unwrap();
        }
        let d: DetailedMosfet = serde_json::from_value(v.clone()).unwrap();
        assert_eq!((d.alpha, d.dibl, d.body), (2.0, 0.0, None));
        d.model().unwrap();
        // The source may not.
        v.as_object_mut().unwrap().remove("source");
        assert!(serde_json::from_value::<DetailedMosfet>(v).is_err());
    }

    #[test]
    fn wrong_values_name_their_field() {
        type Change = fn(&mut DetailedMosfet);
        let cases: [(&str, Change); 9] = [
            ("v_ds_max", |d| d.v_ds_max = 0.0),
            ("transfer", |d| d.transfer.swap(0, 1)),
            ("transfer", |d| d.alpha = 3.0),
            ("capacitances", |d| d.capacitances.clear()),
            ("capacitances", |d| d.capacitances[1].c_rss = 1.0),
            ("model", |d| d.r_ds_on_25 = f64::NAN),
            // Below the threshold voltage of about 5 V.
            ("model", |d| d.v_gs_on = 4.0),
            ("body.recovery", |d| {
                let r = d.body.as_mut().unwrap().recovery.as_mut().unwrap();
                r.q_rr = 1e-9;
            }),
            ("package", |d| d.package.l_d = -1e-9),
        ];
        for (want, change) in cases {
            let mut d = example();
            change(&mut d);
            match d.validate() {
                Err(LibraryError::InvalidValue { field, .. }) => assert_eq!(field, want),
                r => panic!("{want}: {r:?}"),
            }
        }
        let mut d = example();
        d.id = "real-part".into();
        assert!(matches!(
            d.validate(),
            Err(LibraryError::ExampleNotNamedAsExample { .. })
        ));
    }
}
