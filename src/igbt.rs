//! IGBT records: one switch position of an IGBT module or discrete, i.e. an IGBT with its
//! antiparallel (freewheeling) diode, and the mapping to the `jouleon-core` loss parameters
//! [`IgbtParams`], [`DiodeParams`], [`EnergyScaling`] and [`SwitchingEnergyTable`].
//!
//! # Record shape
//!
//! Values are given per switch position (one IGBT + one diode). A half-bridge module therefore
//! has two equal positions and is described by one record.
//!
//! - Conduction: linearised output characteristic `v = V_0(T_j) + r(T_j)·i` ([`LinearOnState`]),
//!   fitted from the datasheet output curves. Temperature coefficients follow the convention of
//!   `jouleon-core` (decided by Lukas for P1-LIB-02): the threshold voltage has an **absolute**
//!   coefficient in V/K, the slope resistance a **relative** coefficient in 1/K.
//! - Switching: E_on/E_off (IGBT) and E_rec (diode) at one test point with the scaling law
//!   [`EnergyScaling`] ([`IgbtSwitching`], [`DiodeRecovery`]), and/or sampled curves
//!   E(I, V, T_j) as [`SwitchingEnergyTable`]. Either may be missing (`None`) when the datasheet
//!   does not give it; the mapping then reports [`LibraryError::MissingValue`] instead of
//!   guessing.
//! - Thermal: junction-to-case Foster networks of IGBT and diode.
//!
//! The library only stores and maps values. Evaluating losses (scaling, interpolation,
//! temperature dependence) is done by `jouleon-core`.

use jouleon_core::losses::{
    DiodeParams, EnergyScaling, FreewheelKind, IgbtParams, SwitchingEnergyTable,
};
use jouleon_core::thermal::Foster;
use serde::{Deserialize, Serialize};

use crate::{validate_provenance, LibraryError, Source};

/// Lowest valid temperature in °C (absolute zero is excluded).
const T_ABS_ZERO: f64 = -273.15;

/// Package kind of an IGBT record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgbtPackage {
    /// Discrete device (e.g. TO-247) with co-packed antiparallel diode.
    Discrete,
    /// Power module; the record describes one switch position (IGBT + diode).
    Module,
}

/// Linearised on-state characteristic `v(i, T_j) = V_0(T_j) + r(T_j)·i` of an IGBT (V_CE0, r_CE)
/// or a diode (V_F0, r_F), with linear temperature dependence:
///
/// ```text
/// V_0(T_j) = v_0_ref + v_0_tc · (T_j − t_j_ref)          (absolute coefficient, V/K)
/// r(T_j)   = r_ref · (1 + r_tc · (T_j − t_j_ref))         (relative coefficient, 1/K)
/// ```
///
/// Reference: Graovac, Pürschel, *IGBT Power Losses Calculation Using the Data-Sheet
/// Parameters*, Infineon AN v1.1, 2009, section 2; convention as in
/// `jouleon_core::losses::igbt`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinearOnState {
    /// Reference junction temperature of `v_0_ref` and `r_ref` in °C. Range: > −273.15.
    pub t_j_ref: f64,
    /// Threshold voltage at `t_j_ref` in V. Range: ≥ 0.
    pub v_0_ref: f64,
    /// Absolute temperature coefficient of the threshold voltage in V/K (usually < 0).
    pub v_0_tc: f64,
    /// Slope resistance at `t_j_ref` in Ω. Range: ≥ 0.
    pub r_ref: f64,
    /// Relative temperature coefficient of the slope resistance in 1/K (e.g. 0.004 = +0.4 %/K).
    pub r_tc: f64,
}

impl LinearOnState {
    /// Checks the ranges stated on the fields. Error message names the offending field.
    pub fn check(&self) -> Result<(), String> {
        if !(self.t_j_ref.is_finite() && self.t_j_ref > T_ABS_ZERO) {
            return Err(format!(
                "t_j_ref must be finite and > −273.15 °C, got {}",
                self.t_j_ref
            ));
        }
        for (name, x) in [("v_0_ref", self.v_0_ref), ("r_ref", self.r_ref)] {
            if !(x.is_finite() && x >= 0.0) {
                return Err(format!("{name} must be finite and ≥ 0, got {x}"));
            }
        }
        for (name, x) in [("v_0_tc", self.v_0_tc), ("r_tc", self.r_tc)] {
            if !x.is_finite() {
                return Err(format!("{name} must be finite, got {x}"));
            }
        }
        Ok(())
    }
}

/// IGBT switching energies at one datasheet test point with their scaling law.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IgbtSwitching {
    /// Turn-on energy E_on at the test point of `scaling` in J. Range: ≥ 0.
    pub e_on_ref: f64,
    /// Turn-off energy E_off at the test point of `scaling` in J. Range: ≥ 0.
    pub e_off_ref: f64,
    /// Test point (I_ref in A, V_ref in V, T_j,ref in °C) and scaling exponents.
    pub scaling: EnergyScaling,
}

/// Diode reverse-recovery energy at one datasheet test point with its scaling law.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiodeRecovery {
    /// Reverse-recovery energy E_rec at the test point of `scaling` in J. Range: ≥ 0.
    pub e_rec_ref: f64,
    /// Test point (I_ref in A, V_ref in V, T_j,ref in °C) and scaling exponents.
    pub scaling: EnergyScaling,
}

/// IGBT part of a record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IgbtChip {
    /// Linearised output characteristic (V_CE0 in V, r_CE in Ω).
    pub on_state: LinearOnState,
    /// E_on/E_off at a test point, or `None` when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switching: Option<IgbtSwitching>,
    /// Sampled turn-on energy curve E_on(I, V, T_j) (A, V, °C → J), or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e_on_table: Option<SwitchingEnergyTable>,
    /// Sampled turn-off energy curve E_off(I, V, T_j) (A, V, °C → J), or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e_off_table: Option<SwitchingEnergyTable>,
    /// Turn-on gate resistance of the switching-energy test in Ω (test condition; also applies
    /// to the diode's E_rec), or `None` when not stated. Range: ≥ 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r_g_on: Option<f64>,
    /// Turn-off gate resistance of the switching-energy test in Ω, or `None`. Range: ≥ 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r_g_off: Option<f64>,
    /// Junction-to-case thermal model of the IGBT (R in K/W, τ in s).
    pub z_th_jc: Foster,
}

/// Antiparallel diode part of a record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiodeChip {
    /// Linearised forward characteristic (V_F0 in V, r_F in Ω).
    pub on_state: LinearOnState,
    /// E_rec at a test point, or `None` when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<DiodeRecovery>,
    /// SiC Schottky diode: no reverse recovery (since library format 6). Then `recovery` and `e_rec_table` must
    /// be `None`, and the diode counts as a freewheeling device without recovery
    /// ([`FreewheelKind::WithoutRecovery`]). False (default, omitted in files): a diode with recovery, whose
    /// energy may be missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recovery_free: bool,
    /// Sampled reverse-recovery energy curve E_rec(I, V, T_j) (A, V, °C → J), or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e_rec_table: Option<SwitchingEnergyTable>,
    /// Junction-to-case thermal model of the diode (R in K/W, τ in s).
    pub z_th_jc: Foster,
}

/// An IGBT switch position (IGBT + antiparallel diode) of a module or discrete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IgbtRecord {
    /// Unique library id (unique across all device classes of a library).
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Technology, e.g. "Si IGBT (trench field-stop)".
    pub technology: String,
    /// Discrete or module.
    pub package: IgbtPackage,
    /// Collector-emitter blocking voltage V_CES in V. Range: > 0.
    pub v_ces_max: f64,
    /// Nominal collector current I_C,nom per switch position in A. Range: > 0.
    pub i_c_nom: f64,
    /// IGBT data.
    pub igbt: IgbtChip,
    /// Antiparallel diode data.
    pub diode: DiodeChip,
    /// Maximum junction temperature in °C of IGBT and diode for continuous operation: the
    /// datasheet's T_vj,op,max where it gives one (e.g. 150 °C for a module whose absolute
    /// T_vj,max is 175 °C), else T_vj,max (since library format 3). Range: finite,
    /// −273.15 < T ≤ [`crate::T_J_MAX_LIMIT`]. `None`: not stated, no limit check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_j_max: Option<f64>,
    /// Where the values of this record come from. Required; there is no default.
    pub source: Source,
}

impl IgbtRecord {
    /// Returns `true` if this is a generic example part (source kind `example`).
    pub fn is_example(&self) -> bool {
        self.source.is_example()
    }

    fn invalid(&self, field: &'static str, message: impl ToString) -> LibraryError {
        LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message: message.to_string(),
        }
    }

    fn missing(&self, field: &'static str) -> LibraryError {
        LibraryError::MissingValue {
            id: self.id.clone(),
            field,
        }
    }

    /// Checks the provenance rules (same as [`crate::Switch::validate`]) and the value ranges:
    /// `v_ces_max` and `i_c_nom` finite and > 0, on-state characteristics, energy test points,
    /// tables and Foster networks within the ranges of their `jouleon-core` types, gate
    /// resistances finite and ≥ 0.
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        crate::validate_t_j_max(&self.id, self.t_j_max)?;
        for (field, x) in [("v_ces_max", self.v_ces_max), ("i_c_nom", self.i_c_nom)] {
            if !(x.is_finite() && x > 0.0) {
                return Err(self.invalid(field, format!("must be finite and > 0, got {x}")));
            }
        }
        for (field, x) in [
            ("igbt.r_g_on", self.igbt.r_g_on),
            ("igbt.r_g_off", self.igbt.r_g_off),
        ] {
            if let Some(x) = x {
                if !(x.is_finite() && x >= 0.0) {
                    return Err(self.invalid(field, format!("must be finite and ≥ 0, got {x}")));
                }
            }
        }
        self.igbt
            .on_state
            .check()
            .map_err(|m| self.invalid("igbt.on_state", m))?;
        self.diode
            .on_state
            .check()
            .map_err(|m| self.invalid("diode.on_state", m))?;
        // With the on-state checked, the core validators only add the switching checks.
        if self.igbt.switching.is_some() {
            self.igbt_params()?
                .validate()
                .map_err(|e| self.invalid("igbt.switching", e))?;
        }
        if self.diode.recovery_free
            && (self.diode.recovery.is_some() || self.diode.e_rec_table.is_some())
        {
            return Err(self.invalid(
                "diode.recovery_free",
                "a diode without recovery has no recovery energy",
            ));
        }
        if self.diode.recovery.is_some() {
            self.diode_params()?
                .validate()
                .map_err(|e| self.invalid("diode.recovery", e))?;
        }
        for (field, table) in [
            ("igbt.e_on_table", &self.igbt.e_on_table),
            ("igbt.e_off_table", &self.igbt.e_off_table),
            ("diode.e_rec_table", &self.diode.e_rec_table),
        ] {
            if let Some(t) = table {
                t.validate().map_err(|e| self.invalid(field, e))?;
            }
        }
        for (field, z) in [
            ("igbt.z_th_jc", &self.igbt.z_th_jc),
            ("diode.z_th_jc", &self.diode.z_th_jc),
        ] {
            check_foster(z).map_err(|m| self.invalid(field, m))?;
        }
        Ok(())
    }

    /// Maps the IGBT data to [`IgbtParams`] (on-state and scaled switching energies; field by
    /// field, no conversion: the record uses the same units and coefficient convention).
    ///
    /// Errors with [`LibraryError::MissingValue`] (`"igbt.switching"`) when the record has no
    /// E_on/E_off test point. Ranges are not checked here; see [`IgbtRecord::validate`].
    pub fn igbt_params(&self) -> Result<IgbtParams, LibraryError> {
        let on = &self.igbt.on_state;
        let sw = self
            .igbt
            .switching
            .as_ref()
            .ok_or_else(|| self.missing("igbt.switching"))?;
        Ok(IgbtParams {
            t_j_ref: on.t_j_ref,
            v_ce0_ref: on.v_0_ref,
            v_ce0_tc: on.v_0_tc,
            r_ce_ref: on.r_ref,
            r_ce_tc: on.r_tc,
            e_on_ref: sw.e_on_ref,
            e_off_ref: sw.e_off_ref,
            e_scaling: sw.scaling.clone(),
        })
    }

    /// Maps the diode data to [`DiodeParams`].
    ///
    /// A diode without recovery has the energy 0. Errors with [`LibraryError::MissingValue`]
    /// (`"diode.recovery"`) when the record of another diode has no E_rec test point.
    pub fn diode_params(&self) -> Result<DiodeParams, LibraryError> {
        let on = &self.diode.on_state;
        let (e_rec_ref, e_scaling, recovery) = match &self.diode.recovery {
            Some(rec) => (rec.e_rec_ref, rec.scaling.clone(), None),
            // The scaling law of an energy of 0: any valid test point.
            None if self.diode.recovery_free => (
                0.0,
                EnergyScaling::linear(self.i_c_nom, self.v_ces_max, on.t_j_ref),
                Some(FreewheelKind::WithoutRecovery),
            ),
            None => return Err(self.missing("diode.recovery")),
        };
        Ok(DiodeParams {
            t_j_ref: on.t_j_ref,
            v_f0_ref: on.v_0_ref,
            v_f0_tc: on.v_0_tc,
            r_f_ref: on.r_ref,
            r_f_tc: on.r_tc,
            e_rec_ref,
            recovery,
            e_scaling,
        })
    }

    /// Sampled E_on(I, V, T_j) table, or [`LibraryError::MissingValue`] (`"igbt.e_on_table"`).
    pub fn e_on_table(&self) -> Result<&SwitchingEnergyTable, LibraryError> {
        self.igbt
            .e_on_table
            .as_ref()
            .ok_or_else(|| self.missing("igbt.e_on_table"))
    }

    /// Sampled E_off(I, V, T_j) table, or [`LibraryError::MissingValue`] (`"igbt.e_off_table"`).
    pub fn e_off_table(&self) -> Result<&SwitchingEnergyTable, LibraryError> {
        self.igbt
            .e_off_table
            .as_ref()
            .ok_or_else(|| self.missing("igbt.e_off_table"))
    }

    /// Sampled E_rec(I, V, T_j) table, or [`LibraryError::MissingValue`] (`"diode.e_rec_table"`).
    pub fn e_rec_table(&self) -> Result<&SwitchingEnergyTable, LibraryError> {
        self.diode
            .e_rec_table
            .as_ref()
            .ok_or_else(|| self.missing("diode.e_rec_table"))
    }
}

/// Foster network ranges: at least one element, each `r` finite and ≥ 0 (K/W), `tau` finite
/// and > 0 (s).
pub(crate) fn check_foster(z: &Foster) -> Result<(), String> {
    if z.elements.is_empty() {
        return Err("needs at least one element".into());
    }
    for (k, e) in z.elements.iter().enumerate() {
        if !(e.r.is_finite() && e.r >= 0.0 && e.tau.is_finite() && e.tau > 0.0) {
            return Err(format!(
                "element {k}: r must be finite and ≥ 0 and tau finite and > 0, got r = {}, tau = {}",
                e.r, e.tau
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{builtin_igbts, find_igbt, DatasheetRef, ExtractedBy};

    fn record() -> IgbtRecord {
        find_igbt("example-igbt-1200v-100a").unwrap()
    }

    #[test]
    fn builtin_records_are_valid() {
        for r in builtin_igbts() {
            r.validate().unwrap();
            assert!(r.is_example(), "{}", r.id);
        }
    }

    #[test]
    fn missing_switching_data_is_reported_not_guessed() {
        let mut r = record();
        r.igbt.switching = None;
        r.diode.recovery = None;
        r.igbt.e_on_table = None;
        r.igbt.e_off_table = None;
        r.diode.e_rec_table = None;
        // A record without switching data is still valid (conduction-only use).
        r.validate().unwrap();
        let missing = |field| {
            Err::<(), _>(LibraryError::MissingValue {
                id: r.id.clone(),
                field,
            })
        };
        assert_eq!(r.igbt_params().map(|_| ()), missing("igbt.switching"));
        assert_eq!(r.diode_params().map(|_| ()), missing("diode.recovery"));
        assert_eq!(r.e_on_table().map(|_| ()), missing("igbt.e_on_table"));
        assert_eq!(r.e_off_table().map(|_| ()), missing("igbt.e_off_table"));
        assert_eq!(r.e_rec_table().map(|_| ()), missing("diode.e_rec_table"));
    }

    /// A Schottky diode is not a diode with missing data: energy 0 and stated as free of recovery.
    #[test]
    fn schottky_diode_maps_to_a_device_without_recovery() {
        let r = find_igbt("example-igbt-sic-diode-1200v").unwrap();
        let d = r.diode_params().unwrap();
        d.validate().unwrap();
        assert_eq!(d.e_rec(40.0, 800.0, 125.0).unwrap(), 0.0);
        assert_eq!(d.freewheel_kind(), Some(FreewheelKind::WithoutRecovery));
        let pn = record().diode_params().unwrap();
        assert_eq!(pn.freewheel_kind(), Some(FreewheelKind::WithRecovery));
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        type Mutate = fn(&mut IgbtRecord);
        let cases: [(&str, Mutate); 14] = [
            ("v_ces_max", |r| r.v_ces_max = 0.0),
            ("i_c_nom", |r| r.i_c_nom = f64::NAN),
            ("igbt.r_g_on", |r| r.igbt.r_g_on = Some(-1.0)),
            ("igbt.r_g_off", |r| r.igbt.r_g_off = Some(f64::INFINITY)),
            ("igbt.on_state", |r| r.igbt.on_state.v_0_ref = -0.1),
            ("igbt.on_state", |r| r.igbt.on_state.t_j_ref = -300.0),
            ("diode.on_state", |r| r.diode.on_state.r_tc = f64::NAN),
            ("igbt.switching", |r| {
                r.igbt.switching.as_mut().unwrap().e_off_ref = -1e-3
            }),
            ("igbt.switching", |r| {
                r.igbt.switching.as_mut().unwrap().scaling.i_ref = 0.0
            }),
            ("diode.recovery", |r| {
                r.diode.recovery.as_mut().unwrap().scaling.k_v = -0.6
            }),
            ("igbt.e_on_table", |r| {
                r.igbt.e_on_table.as_mut().unwrap().energies.pop();
            }),
            ("igbt.z_th_jc", |r| r.igbt.z_th_jc.elements.clear()),
            ("diode.z_th_jc", |r| r.diode.z_th_jc.elements[0].tau = 0.0),
            ("diode.recovery_free", |r| r.diode.recovery_free = true),
        ];
        for (field, mutate) in cases {
            let mut r = record();
            mutate(&mut r);
            match r.validate() {
                Err(LibraryError::InvalidValue { field: f, .. }) if f == field => {}
                other => panic!("{field}: {other:?}"),
            }
        }
    }

    #[test]
    fn provenance_rules_apply_to_igbt_records() {
        let mut r = record();
        r.source = Source::Datasheet(DatasheetRef {
            title: "Fictional test datasheet".into(),
            manufacturer: "Fictional Test Manufacturer".into(),
            document_number: None,
            revision: "Rev. 1.0".into(),
            page: "p. 4".into(),
            url: None,
            extracted_by: ExtractedBy::Manual { by: "test".into() },
        });
        assert_eq!(
            r.validate(),
            Err(LibraryError::ExampleClaimsDatasheet { id: r.id.clone() })
        );
        // Same record under a non-example (fictional fixture) id is fine with a datasheet.
        r.id = "fixture-fictional-igbt".into();
        r.validate().unwrap();
        // ... but not with the example marker.
        r.source = Source::Example {
            note: String::new(),
        };
        assert_eq!(
            r.validate(),
            Err(LibraryError::ExampleNotNamedAsExample { id: r.id.clone() })
        );
    }

    #[test]
    fn package_serialises_snake_case() {
        assert_eq!(
            serde_json::to_string(&IgbtPackage::Discrete).unwrap(),
            "\"discrete\""
        );
        assert_eq!(
            serde_json::to_string(&IgbtPackage::Module).unwrap(),
            "\"module\""
        );
    }
}
