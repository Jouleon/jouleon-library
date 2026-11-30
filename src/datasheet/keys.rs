//! The datasheet values the import knows, their units, plausible ranges and where they go in a
//! library record ([`crate::Switch`] or [`crate::IgbtRecord`]).
//!
//! Three kinds of keys:
//!
//! - **Datasheet table values** the heuristic extractor looks for (ratings, R_DS(on), Q_g,
//!   E_on/E_off, R_th(j-c), V_F, Q_rr, …).
//! - **Test conditions** of the switching energies (`e_test_*`), taken from the conditions of
//!   the E_on (or E_rec) row.
//! - **User input** (`needs_user_input`): model parameters a datasheet table does not give
//!   directly (temperature coefficients, Foster time constants, linearised on-state
//!   characteristics, energy scaling exponents). They are fitted or read from curves by the
//!   user; the import never guesses them.
//!
//! Plausibility ranges are wide sanity bounds for power semiconductors (they catch unit and
//! prefix mistakes such as mΩ read as Ω, or µJ as J), not specification limits. All bounds are
//! inclusive and in the SI unit of the key.

use serde::{Deserialize, Serialize};

use super::units::Dimension;
use super::DeviceKind;

/// A value of a datasheet candidate. Serialised in snake_case (e.g. `"r_ds_on_25"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKey {
    /// Drain-source voltage rating V_DS in V (MOSFET, required → `Switch::v_ds_max`).
    VDsMax,
    /// Collector-emitter voltage rating V_CES in V (IGBT, required → `v_ces_max`).
    VCesMax,
    /// Continuous drain current I_D in A (MOSFET, information only).
    IDNom,
    /// Nominal collector current I_C,nom in A (IGBT, required → `i_c_nom`).
    ICNom,
    /// R_DS(on) at T_j = 25 °C in Ω (MOSFET, required → `r_ds_on_25`; typ. value preferred).
    #[serde(rename = "r_ds_on_25")]
    RDsOn25,
    /// R_DS(on) at the highest listed T_j in Ω (MOSFET, information for `r_ds_on_tc`).
    RDsOnHot,
    /// Linear temperature coefficient of R_DS(on) in 1/K (MOSFET, user input → `r_ds_on_tc`).
    RDsOnTc,
    /// Collector-emitter saturation voltage V_CE(sat) in V (IGBT, information only).
    VCeSat,
    /// Total gate charge Q_g in C (information only; the record has no gate-charge field).
    QG,
    /// Diode forward voltage V_F (or MOSFET body diode V_SD) in V (information only).
    VF,
    /// Diode reverse-recovery charge Q_rr in C (information only).
    QRr,
    /// Turn-on energy E_on in J (MOSFET required; IGBT switching group → `e_on_ref`).
    EOn,
    /// Turn-off energy E_off in J (MOSFET required; IGBT switching group → `e_off_ref`).
    EOff,
    /// Total switching energy E_ts in J (information only; cannot be split into E_on/E_off).
    ETs,
    /// Diode reverse-recovery energy E_rec in J (IGBT recovery group → `e_rec_ref`).
    ERec,
    /// Test current of the switching energies in A (→ `i_ref`).
    ETestCurrent,
    /// Test voltage of the switching energies in V (→ `v_ref`).
    ETestVoltage,
    /// Test junction temperature of the switching energies in °C (IGBT → scaling `t_j_ref`).
    ETestTJ,
    /// Gate resistance of the switching-energy test in Ω (IGBT → `r_g_on` and `r_g_off`).
    ETestRG,
    /// IGBT energy current exponent K_i, dimensionless (user input).
    IgbtEKI,
    /// IGBT energy voltage exponent K_v, dimensionless (user input).
    IgbtEKV,
    /// IGBT energy temperature coefficient in 1/K (user input).
    IgbtETc,
    /// Diode E_rec current exponent K_i, dimensionless (user input).
    DiodeEKI,
    /// Diode E_rec voltage exponent K_v, dimensionless (user input).
    DiodeEKV,
    /// Diode E_rec temperature coefficient in 1/K (user input).
    DiodeETc,
    /// Junction-to-case thermal resistance R_th(j-c) in K/W (of the IGBT for an IGBT record).
    RThJc,
    /// Time constant of the one-element Foster model of Z_th(j-c) in s (user input, from the
    /// Z_th curve).
    TauThJc,
    /// Junction-to-case thermal resistance of the antiparallel diode in K/W (IGBT).
    RThJcDiode,
    /// Time constant of the diode's one-element Foster model in s (IGBT, user input).
    TauThJcDiode,
    /// Reference junction temperature of the IGBT on-state fit in °C (user input).
    IgbtOnTJRef,
    /// IGBT threshold voltage V_CE0 at the reference temperature in V (user input, fitted from
    /// the output characteristic).
    IgbtVCe0,
    /// Absolute temperature coefficient of V_CE0 in V/K (user input).
    IgbtVCe0Tc,
    /// IGBT slope resistance r_CE at the reference temperature in Ω (user input).
    IgbtRCe,
    /// Relative temperature coefficient of r_CE in 1/K (user input).
    IgbtRCeTc,
    /// Reference junction temperature of the diode forward fit in °C (user input).
    DiodeOnTJRef,
    /// Diode threshold voltage V_F0 at the reference temperature in V (user input).
    DiodeVF0,
    /// Absolute temperature coefficient of V_F0 in V/K (user input).
    DiodeVF0Tc,
    /// Diode slope resistance r_F at the reference temperature in Ω (user input).
    DiodeRF,
    /// Relative temperature coefficient of r_F in 1/K (user input).
    DiodeRFTc,
}

/// Groups of IGBT keys that are optional as a whole but complete once one value is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// IGBT E_on/E_off at a test point with scaling exponents (`IgbtRecord::igbt.switching`).
    IgbtSwitching,
    /// Diode E_rec at a test point with scaling exponents (`IgbtRecord::diode.recovery`).
    DiodeRecovery,
    /// The shared test point (current, voltage, T_j) of either group.
    AnySwitching,
}

/// Role of a key for one device kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "group")]
pub enum Requirement {
    /// Needed to build the record.
    Required,
    /// Used if given.
    Optional,
    /// Required once any value of the group is given (see [`Group`]).
    InGroup(Group),
    /// Shown for information; not stored in the record.
    Info,
    /// Does not exist for this device kind.
    NotApplicable,
}

/// Static description of a [`FieldKey`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeySpec {
    /// The key.
    pub key: FieldKey,
    /// Symbol for display, e.g. `"R_DS(on)"`.
    pub symbol: &'static str,
    /// Dimension (and SI unit) of the value.
    pub dimension: Dimension,
    /// Plausible range (inclusive) in the SI unit.
    pub range: (f64, f64),
    /// `true` if a datasheet table does not give the value directly (the user enters it).
    pub needs_user_input: bool,
    /// Role for MOSFET records.
    pub mosfet: Requirement,
    /// Role for IGBT records.
    pub igbt: Requirement,
    /// Short help for the import dialog.
    pub hint: &'static str,
}

impl KeySpec {
    /// Role of the key for `kind`.
    pub fn requirement(&self, kind: DeviceKind) -> Requirement {
        match kind {
            DeviceKind::Mosfet => self.mosfet,
            DeviceKind::Igbt => self.igbt,
        }
    }
}

use Dimension as D;
use Group::*;
use Requirement::*;

const V_RANGE: (f64, f64) = (1.0, 1e4);
const I_RANGE: (f64, f64) = (1e-3, 1e5);
const E_RANGE: (f64, f64) = (0.0, 100.0);
const Q_RANGE: (f64, f64) = (1e-12, 1e-2);
const RTH_RANGE: (f64, f64) = (1e-4, 100.0);
const TAU_RANGE: (f64, f64) = (1e-7, 1e3);
const TJ_RANGE: (f64, f64) = (-60.0, 250.0);
const TC_RANGE: (f64, f64) = (-0.05, 0.05);
const VTC_RANGE: (f64, f64) = (-0.05, 0.05);
const EXP_RANGE: (f64, f64) = (0.0, 3.0);
const VON_RANGE: (f64, f64) = (0.0, 20.0);
const R_ON_RANGE: (f64, f64) = (0.0, 1e3);
/// R_DS(on) of power devices: 10 µΩ … 20 Ω (a lost "m" prefix of a 45 mΩ part fails).
const RDSON_RANGE: (f64, f64) = (1e-5, 20.0);

/// Specs in the order of [`FieldKey`] (checked by a test).
const SPECS: [KeySpec; 39] = [
    spec(FieldKey::VDsMax, "V_DS", D::Voltage, V_RANGE, false, Required, NotApplicable, "Drain-source voltage rating (maximum ratings table)"),
    spec(FieldKey::VCesMax, "V_CES", D::Voltage, V_RANGE, false, NotApplicable, Required, "Collector-emitter voltage rating (maximum ratings table)"),
    spec(FieldKey::IDNom, "I_D", D::Current, I_RANGE, false, Info, NotApplicable, "Continuous drain current (rating; depends on T_C)"),
    spec(FieldKey::ICNom, "I_C,nom", D::Current, I_RANGE, false, NotApplicable, Required, "Nominal collector current"),
    spec(FieldKey::RDsOn25, "R_DS(on) (25 °C)", D::Resistance, RDSON_RANGE, false, Required, NotApplicable, "On-state resistance at T_j = 25 °C, typical value"),
    spec(FieldKey::RDsOnHot, "R_DS(on) (hot)", D::Resistance, RDSON_RANGE, false, Info, NotApplicable, "On-state resistance at elevated T_j (helps to determine the temperature coefficient)"),
    spec(FieldKey::RDsOnTc, "α(R_DS(on))", D::PerKelvin, TC_RANGE, true, Required, NotApplicable, "Linear temperature coefficient of R_DS(on) in 1/K, from the R_DS(on)(T_j) curve, e.g. (R_hot/R_25 − 1)/(T_hot − 25 °C)"),
    spec(FieldKey::VCeSat, "V_CE(sat)", D::Voltage, VON_RANGE, false, NotApplicable, Info, "Saturation voltage at I_C,nom (for checking the on-state fit)"),
    spec(FieldKey::QG, "Q_g", D::Charge, Q_RANGE, false, Info, Info, "Total gate charge (not stored in the record)"),
    spec(FieldKey::VF, "V_F", D::Voltage, VON_RANGE, false, Info, Info, "Diode forward voltage (for checking the on-state fit)"),
    spec(FieldKey::QRr, "Q_rr", D::Charge, Q_RANGE, false, Info, Info, "Reverse-recovery charge (not stored in the record)"),
    spec(FieldKey::EOn, "E_on", D::Energy, E_RANGE, false, Required, InGroup(IgbtSwitching), "Turn-on energy at the test point"),
    spec(FieldKey::EOff, "E_off", D::Energy, E_RANGE, false, Required, InGroup(IgbtSwitching), "Turn-off energy at the test point"),
    spec(FieldKey::ETs, "E_ts", D::Energy, E_RANGE, false, Info, Info, "Total switching energy (cannot be split into E_on and E_off)"),
    spec(FieldKey::ERec, "E_rec", D::Energy, E_RANGE, false, NotApplicable, InGroup(DiodeRecovery), "Diode reverse-recovery energy at the test point"),
    spec(FieldKey::ETestCurrent, "I (E test)", D::Current, I_RANGE, false, Required, InGroup(AnySwitching), "Test current of the switching energies"),
    spec(FieldKey::ETestVoltage, "V (E test)", D::Voltage, V_RANGE, false, Required, InGroup(AnySwitching), "Test (DC-link) voltage of the switching energies"),
    spec(FieldKey::ETestTJ, "T_j (E test)", D::Temperature, TJ_RANGE, false, Info, InGroup(AnySwitching), "Test junction temperature of the switching energies"),
    spec(FieldKey::ETestRG, "R_G (E test)", D::Resistance, (0.0, 1e4), false, Info, Optional, "Gate resistance of the switching-energy test"),
    spec(FieldKey::IgbtEKI, "K_i (IGBT)", D::Dimensionless, EXP_RANGE, true, NotApplicable, InGroup(IgbtSwitching), "Current exponent of E_on/E_off, from the E(I_C) curve (1 = linear)"),
    spec(FieldKey::IgbtEKV, "K_v (IGBT)", D::Dimensionless, EXP_RANGE, true, NotApplicable, InGroup(IgbtSwitching), "Voltage exponent of E_on/E_off (application notes: 1.3–1.4)"),
    spec(FieldKey::IgbtETc, "TC_E (IGBT)", D::PerKelvin, TC_RANGE, true, NotApplicable, InGroup(IgbtSwitching), "Temperature coefficient of E_on/E_off in 1/K, from energies at two T_j"),
    spec(FieldKey::DiodeEKI, "K_i (diode)", D::Dimensionless, EXP_RANGE, true, NotApplicable, InGroup(DiodeRecovery), "Current exponent of E_rec, from the E_rec(I_F) curve"),
    spec(FieldKey::DiodeEKV, "K_v (diode)", D::Dimensionless, EXP_RANGE, true, NotApplicable, InGroup(DiodeRecovery), "Voltage exponent of E_rec"),
    spec(FieldKey::DiodeETc, "TC_E (diode)", D::PerKelvin, TC_RANGE, true, NotApplicable, InGroup(DiodeRecovery), "Temperature coefficient of E_rec in 1/K"),
    spec(FieldKey::RThJc, "R_th(j-c)", D::ThermalResistance, RTH_RANGE, false, Required, Required, "Junction-to-case thermal resistance (of the IGBT for an IGBT record)"),
    spec(FieldKey::TauThJc, "τ_th(j-c)", D::Time, TAU_RANGE, true, Required, Required, "Time constant of a one-element Foster model, read from the Z_th(j-c) curve"),
    spec(FieldKey::RThJcDiode, "R_th(j-c) diode", D::ThermalResistance, RTH_RANGE, false, NotApplicable, Required, "Junction-to-case thermal resistance of the diode"),
    spec(FieldKey::TauThJcDiode, "τ_th(j-c) diode", D::Time, TAU_RANGE, true, NotApplicable, Required, "Time constant of the diode's one-element Foster model"),
    spec(FieldKey::IgbtOnTJRef, "T_j,ref (IGBT on-state)", D::Temperature, TJ_RANGE, true, NotApplicable, Required, "Junction temperature of the V_CE0/r_CE fit"),
    spec(FieldKey::IgbtVCe0, "V_CE0", D::Voltage, VON_RANGE, true, NotApplicable, Required, "Threshold voltage of the linearised output characteristic"),
    spec(FieldKey::IgbtVCe0Tc, "dV_CE0/dT", D::VoltPerKelvin, VTC_RANGE, true, NotApplicable, Required, "Absolute temperature coefficient of V_CE0 in V/K (0 if unknown is a guess: enter it deliberately)"),
    spec(FieldKey::IgbtRCe, "r_CE", D::Resistance, R_ON_RANGE, true, NotApplicable, Required, "Slope resistance of the linearised output characteristic"),
    spec(FieldKey::IgbtRCeTc, "α(r_CE)", D::PerKelvin, TC_RANGE, true, NotApplicable, Required, "Relative temperature coefficient of r_CE in 1/K"),
    spec(FieldKey::DiodeOnTJRef, "T_j,ref (diode on-state)", D::Temperature, TJ_RANGE, true, NotApplicable, Required, "Junction temperature of the V_F0/r_F fit"),
    spec(FieldKey::DiodeVF0, "V_F0", D::Voltage, VON_RANGE, true, NotApplicable, Required, "Threshold voltage of the linearised forward characteristic"),
    spec(FieldKey::DiodeVF0Tc, "dV_F0/dT", D::VoltPerKelvin, VTC_RANGE, true, NotApplicable, Required, "Absolute temperature coefficient of V_F0 in V/K"),
    spec(FieldKey::DiodeRF, "r_F", D::Resistance, R_ON_RANGE, true, NotApplicable, Required, "Slope resistance of the linearised forward characteristic"),
    spec(FieldKey::DiodeRFTc, "α(r_F)", D::PerKelvin, TC_RANGE, true, NotApplicable, Required, "Relative temperature coefficient of r_F in 1/K"),
];

#[allow(clippy::too_many_arguments)]
const fn spec(
    key: FieldKey,
    symbol: &'static str,
    dimension: Dimension,
    range: (f64, f64),
    needs_user_input: bool,
    mosfet: Requirement,
    igbt: Requirement,
    hint: &'static str,
) -> KeySpec {
    KeySpec {
        key,
        symbol,
        dimension,
        range,
        needs_user_input,
        mosfet,
        igbt,
        hint,
    }
}

impl FieldKey {
    /// Every key, in declaration order.
    pub fn all() -> impl Iterator<Item = FieldKey> {
        SPECS.iter().map(|s| s.key)
    }

    /// The static description of this key.
    pub fn spec(self) -> &'static KeySpec {
        &SPECS[self as usize]
    }

    /// The serialised name, e.g. `"r_ds_on_25"`.
    pub fn as_str(self) -> String {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::String(s)) => s,
            _ => format!("{self:?}"),
        }
    }

    /// Parses the serialised name (`"e_on"`, `"r_th_jc"`, …).
    pub fn parse(name: &str) -> Option<FieldKey> {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
    }
}

impl std::fmt::Display for FieldKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_are_in_key_order_and_names_round_trip() {
        for (k, s) in SPECS.iter().enumerate() {
            assert_eq!(s.key as usize, k, "{:?}", s.key);
            assert_eq!(FieldKey::parse(&s.key.as_str()), Some(s.key));
            assert!(s.range.0 <= s.range.1);
        }
        assert_eq!(FieldKey::RDsOn25.as_str(), "r_ds_on_25");
        assert_eq!(FieldKey::IgbtVCe0Tc.as_str(), "igbt_v_ce0_tc");
        assert_eq!(FieldKey::ETestTJ.as_str(), "e_test_t_j");
    }
}
