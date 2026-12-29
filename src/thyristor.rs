//! Thyristor records for line-commutated converters (jouleon/jouleon#426) and the mapping to
//! [`DiodeParams`], the conduction model that `jouleon-core` uses for a thyristor.
//!
//! Built in only, not part of the library file. The records so far are generic `example-*` parts;
//! a real part needs its datasheet as [`Source`], as every record.

use jouleon_core::losses::{DiodeParams, EnergyScaling, FreewheelKind};
use jouleon_core::thermal::{Foster, FosterElement};
use serde::{Deserialize, Serialize};

use crate::igbt::check_foster;
use crate::{
    builtin_example_source, validate_provenance, validate_t_j_max, LibraryError, LinearOnState,
    Source,
};

/// A phase control thyristor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ThyristorRecord {
    /// Unique library id (unique across all device classes).
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Technology, e.g. "Si phase control thyristor".
    pub technology: String,
    /// Repetitive peak off-state and reverse voltage V_DRM = V_RRM in V. Range: > 0.
    pub v_drm: f64,
    /// Mean on-state current I_T(AV) at 180° half sine in A. Range: > 0.
    pub i_t_av: f64,
    /// Linearised on-state characteristic v = V_T0 + r_T·i (V, Ω).
    pub on_state: LinearOnState,
    /// Circuit-commutated turn-off time t_q in s at the maximum junction temperature. Range: > 0.
    pub t_q: f64,
    /// Junction-to-case thermal model (R in K/W, τ in s).
    pub z_th_jc: Foster,
    /// Maximum junction temperature in °C; `None`: not stated, no limit check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_j_max: Option<f64>,
    /// Where the values of this record come from. Required; there is no default.
    pub source: Source,
}

impl ThyristorRecord {
    /// Checks the provenance rules (as [`crate::Switch::validate`]) and the ranges stated on the
    /// fields.
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        validate_t_j_max(&self.id, self.t_j_max)?;
        let invalid = |field: &'static str, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        for (field, x) in [
            ("v_drm", self.v_drm),
            ("i_t_av", self.i_t_av),
            ("t_q", self.t_q),
        ] {
            if !(x.is_finite() && x > 0.0) {
                return Err(invalid(field, format!("must be finite and > 0, got {x}")));
            }
        }
        self.on_state.check().map_err(|m| invalid("on_state", m))?;
        check_foster(&self.z_th_jc).map_err(|m| invalid("z_th_jc", m))
    }

    /// Maps the on-state data to [`DiodeParams`]. The recovery energy is 0: at line frequency it is far
    /// below the conduction loss, and the record does not state it.
    pub fn conduction_params(&self) -> DiodeParams {
        let on = &self.on_state;
        DiodeParams {
            t_j_ref: on.t_j_ref,
            v_f0_ref: on.v_0_ref,
            v_f0_tc: on.v_0_tc,
            r_f_ref: on.r_ref,
            r_f_tc: on.r_tc,
            e_rec_ref: 0.0,
            // A thyristor stores charge like a pn diode.
            recovery: Some(FreewheelKind::WithRecovery),
            e_scaling: EnergyScaling::linear(self.i_t_av, self.v_drm, on.t_j_ref),
        }
    }
}

/// The built-in example thyristors (illustrative values, not from any datasheet).
///
/// - `example-thyristor-1200v-50a`: for bridges at 230 V and 400 V mains.
/// - `example-thyristor-1600v-300a`: disc or module size for some 100 kW.
pub fn builtin_thyristors() -> Vec<ThyristorRecord> {
    let foster = |v: [(f64, f64); 3]| Foster {
        elements: v.map(|(r, tau)| FosterElement { r, tau }).to_vec(),
    };
    let example = |id: &str, description: &str, v_drm, i_t_av, v_0_ref, r_ref, t_q, z_th_jc| {
        ThyristorRecord {
            id: id.into(),
            description: description.into(),
            technology: "Si phase control thyristor".into(),
            v_drm,
            i_t_av,
            on_state: LinearOnState {
                t_j_ref: 125.0,
                v_0_ref,
                v_0_tc: 0.0,
                r_ref,
                r_tc: 0.0,
            },
            t_q,
            z_th_jc,
            t_j_max: Some(125.0),
            source: builtin_example_source(),
        }
    };
    vec![
        example(
            "example-thyristor-1200v-50a",
            "Generic 1200 V / 50 A phase control thyristor (example values)",
            1200.0,
            50.0,
            0.85,
            6e-3,
            150e-6,
            foster([(0.05, 2e-3), (0.2, 4e-2), (0.25, 3e-1)]),
        ),
        example(
            "example-thyristor-1600v-300a",
            "Generic 1600 V / 300 A phase control thyristor (example values)",
            1600.0,
            300.0,
            0.9,
            0.8e-3,
            200e-6,
            foster([(0.01, 5e-3), (0.04, 8e-2), (0.05, 8e-1)]),
        ),
    ]
}

/// Finds a built-in thyristor by its id.
pub fn find_thyristor(id: &str) -> Option<ThyristorRecord> {
    builtin_thyristors().into_iter().find(|r| r.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_records_are_valid_examples_with_ids_of_their_own() {
        let all = builtin_thyristors();
        for r in &all {
            r.validate().unwrap();
            assert!(r.source.is_example(), "{}", r.id);
            assert_eq!(find_thyristor(&r.id).as_ref(), Some(r));
            assert!(crate::find(&r.id).is_none() && crate::find_igbt(&r.id).is_none());
            r.conduction_params().validate().unwrap();
        }
        assert_ne!(all[0].id, all[1].id);
    }

    /// Mean loss of a half sine with the peak Î: V_T0·Î/π + r_T·Î²/4 (∫ over half a period).
    #[test]
    fn conduction_loss_of_a_half_sine() {
        let p = find_thyristor("example-thyristor-1200v-50a")
            .unwrap()
            .conduction_params();
        let peak = 100.0;
        let (mean, rms2) = (peak / std::f64::consts::PI, peak * peak / 4.0);
        let loss = p.conduction_loss(mean, rms2.sqrt(), 125.0).unwrap();
        assert!((loss - (0.85 * 31.830_988_618 + 6e-3 * 2500.0)).abs() < 1e-6);
    }

    #[test]
    fn values_out_of_range_are_rejected() {
        type Mutate = fn(&mut ThyristorRecord);
        let cases: [(&str, Mutate); 5] = [
            ("v_drm", |r| r.v_drm = 0.0),
            ("i_t_av", |r| r.i_t_av = f64::NAN),
            ("t_q", |r| r.t_q = -1e-6),
            ("on_state", |r| r.on_state.r_ref = -1.0),
            ("z_th_jc", |r| r.z_th_jc.elements.clear()),
        ];
        for (field, change) in cases {
            let mut r = builtin_thyristors().remove(0);
            change(&mut r);
            match r.validate() {
                Err(LibraryError::InvalidValue { field: f, .. }) if f == field => {}
                other => panic!("{field}: {other:?}"),
            }
        }
    }
}
