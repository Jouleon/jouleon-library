//! # jouleon-library
//!
//! Component library: **generic example parts with illustrative values** (not taken from any real
//! datasheet), so that the CLI, MCP server and app have something to calculate with, and a few
//! real parts with their datasheet as source.
//!
//! Every record carries a [`Source`]: either a datasheet reference (title, manufacturer,
//! revision, page, who extracted it) or the explicit [`Source::Example`] marker. Parts named
//! `example-*` must use the example marker and must not claim a datasheet. Records are checked
//! with [`Switch::validate`] / [`validate_all`]; loading data with a missing source is an error.
//!
//! Device classes: MOSFET-like switches ([`Switch`], [`builtin`], [`find`]) and IGBT switch
//! positions with antiparallel diode ([`IgbtRecord`], [`builtin_igbts`], [`find_igbt`], mapped
//! to the `jouleon-core` IGBT/diode loss parameters in [`igbt`]) and magnetic core materials
//! ([`MagneticMaterial`], [`builtin_magnetic_materials`], [`find_magnetic_material`], mapped to
//! `jouleon_core::losses::SteinmetzParams` in [`magnetics`]). Limits of the conducted emission
//! ([`EmissionLimit`], [`builtin_emission_limits`]) are in [`limits`], those of the radiated emission
//! ([`RadiatedLimit`]) in [`radiated_limits`], core materials of common-mode
//! chokes ([`ChokeMaterial`]) and IGBTs with real edges ([`DetailedIgbt`]) in [`emc`].
//!
//! Datasheet import ([`datasheet`]): PDF text per page (feature `pdf`, default on), a
//! heuristic extractor and the assistant's proposals produce an unconfirmed
//! [`datasheet::DatasheetCandidate`] with page and quote per value; [`datasheet::confirm`]
//! builds a record only from values the user has confirmed.

pub mod datasheet;
pub mod detailed;
pub mod emc;
mod error;
pub mod file;
pub mod harmonic_limits;
pub mod igbt;
pub mod limits;
pub mod magnetics;
mod magnetics_parts;
pub mod merge;
mod parts;
pub mod provenance;
pub mod radiated_limits;
pub mod thyristor;

pub use detailed::{
    builtin_detailed_mosfets, find_detailed_mosfet, BodyDiode, DetailedMosfet, TransferPoint,
};
pub use emc::{
    builtin_choke_materials, builtin_detailed_igbts, find_choke_material, find_detailed_igbt,
    ChokeMaterial, DetailedIgbt,
};
pub use error::LibraryError;
pub use file::{
    from_json, library_from_record_files, library_record_files, read_library, read_record,
    record_file_name, to_json, validate_library, write_library, write_record, Library,
    FORMAT_VERSION,
};
pub use harmonic_limits::{builtin_harmonic_limits, find_harmonic_limit, HarmonicLimit};
pub use igbt::{
    DiodeChip, DiodeRecovery, IgbtChip, IgbtPackage, IgbtRecord, IgbtSwitching, LinearOnState,
};
pub use limits::{builtin_emission_limits, find_emission_limit, EmissionLimit, LimitSource};
pub use magnetics::{
    builtin_magnetic_cores, builtin_magnetic_materials, find_magnetic_core, find_magnetic_material,
    MagneticCore, MagneticMaterial, SteinmetzFitRange,
};
pub use provenance::{is_example_id, DatasheetRef, ExtractedBy, Source, EXAMPLE_ID_PREFIX};

pub use radiated_limits::{builtin_radiated_limits, find_radiated_limit, RadiatedLimit};

pub use thyristor::{builtin_thyristors, find_thyristor, ThyristorRecord};

use jouleon_core::losses::{
    EnergyScaling, FreewheelData, FreewheelKind, MosfetParams, SwitchingEnergyTable, TurnOnEnergy,
};
use jouleon_core::thermal::{Foster, FosterElement};
use serde::{Deserialize, Serialize};

/// A semiconductor switch with its loss and thermal model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Switch {
    /// Unique library id.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Technology, e.g. "Si MOSFET", "SiC MOSFET", "GaN HEMT".
    pub technology: String,
    /// Maximum drain-source voltage in V.
    pub v_ds_max: f64,
    /// Conduction and switching loss parameters (units: see [`MosfetParams`]).
    pub electrical: MosfetParams,
    /// Junction to case thermal model (R in K/W, tau in s).
    pub z_th_jc: Foster,
    /// Maximum junction temperature T_j,max in °C (absolute maximum rating of the datasheet;
    /// since library format 3). Range: finite, −273.15 < T_j,max ≤ 500 °C. `None`: not
    /// stated, no limit check. Results warn when T_j exceeds it
    /// (`jouleon_core::losses::junction_temperature_warning`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_j_max: Option<f64>,
    /// Where the values of this record come from. Required; there is no default.
    pub source: Source,
}

impl Switch {
    /// Returns `true` if this is a generic example part (source kind `example`).
    pub fn is_example(&self) -> bool {
        self.source.is_example()
    }

    /// Checks the provenance rules for this record:
    ///
    /// - `id` and `description` are not blank;
    /// - an id starting with `example-` requires [`Source::Example`] (no datasheet claim);
    /// - [`Source::Example`] requires an `example-*` id and a description that contains the
    ///   word "example";
    /// - for [`Source::Datasheet`], title, manufacturer, revision and page are not blank, and an
    ///   AI import names its reviewer;
    /// - a second turn-on energy is finite and ≥ 0 and comes with the freewheeling diode of the first one.
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        validate_t_j_max(&self.id, self.t_j_max)?;
        let invalid = |message: &str| {
            Err(LibraryError::InvalidValue {
                id: self.id.clone(),
                field: "electrical.freewheel",
                message: message.into(),
            })
        };
        match (
            &self.electrical.freewheel.e_on_other,
            self.electrical.freewheel.e_on_diode,
        ) {
            (Some(_), None) => {
                invalid("a second turn-on energy needs the freewheeling diode of the first one")
            }
            (Some(e), _) if !(e.e_ref.is_finite() && e.e_ref >= 0.0 && e.tc.is_finite()) => {
                invalid("the second turn-on energy must be finite and ≥ 0")
            }
            _ => Ok(()),
        }
    }
}

/// Highest accepted maximum junction temperature in °C: above every semiconductor rating in
/// use (SiC dies are rated ≤ 200 °C, packages lower), so a larger value is a unit error
/// (e.g. kelvin entered as °C would still pass; 500 catches mK or K·10 slips).
pub const T_J_MAX_LIMIT: f64 = 500.0;

/// Checks an optional maximum junction temperature in °C: finite and −273.15 < T ≤
/// [`T_J_MAX_LIMIT`].
pub(crate) fn validate_t_j_max(id: &str, t_j_max: Option<f64>) -> Result<(), LibraryError> {
    match t_j_max {
        Some(t) if !(t.is_finite() && t > -273.15 && t <= T_J_MAX_LIMIT) => {
            Err(LibraryError::InvalidValue {
                id: id.to_owned(),
                field: "t_j_max",
                message: format!(
                    "maximum junction temperature {t} °C must be finite, above -273.15 °C and \
                     at most {T_J_MAX_LIMIT} °C"
                ),
            })
        }
        _ => Ok(()),
    }
}

/// Provenance rules shared by every record type ([`Switch`], [`IgbtRecord`]); see
/// [`Switch::validate`] for the list.
pub(crate) fn validate_provenance(
    id: &str,
    description: &str,
    source: &Source,
) -> Result<(), LibraryError> {
    let empty = |field: &'static str| LibraryError::EmptyField {
        id: id.to_owned(),
        field,
    };
    if is_blank(id) {
        return Err(empty("id"));
    }
    if is_blank(description) {
        return Err(empty("description"));
    }
    match (source, is_example_id(id)) {
        (Source::Datasheet(_), true) => {
            return Err(LibraryError::ExampleClaimsDatasheet { id: id.to_owned() })
        }
        (Source::Example { .. }, false) => {
            return Err(LibraryError::ExampleNotNamedAsExample { id: id.to_owned() })
        }
        (Source::Example { .. }, true) => {
            if !description.to_lowercase().contains("example") {
                return Err(LibraryError::ExampleDescriptionMissingMarker { id: id.to_owned() });
            }
        }
        (Source::Datasheet(d), false) => {
            for (field, value) in [
                ("source.title", &d.title),
                ("source.manufacturer", &d.manufacturer),
                ("source.revision", &d.revision),
                ("source.page", &d.page),
            ] {
                if is_blank(value) {
                    return Err(empty(field));
                }
            }
            if let Some(n) = &d.document_number {
                if is_blank(n) {
                    return Err(empty("source.document_number"));
                }
            }
            if let ExtractedBy::AiImport { reviewer } = &d.extracted_by {
                if is_blank(reviewer) {
                    return Err(empty("source.extracted_by.reviewer"));
                }
            }
        }
    }
    Ok(())
}

/// Validates every record ([`Switch::validate`]) and checks that ids are unique.
pub fn validate_all(parts: &[Switch]) -> Result<(), LibraryError> {
    let mut seen = std::collections::HashSet::new();
    for p in parts {
        p.validate()?;
        if !seen.insert(p.id.as_str()) {
            return Err(LibraryError::DuplicateId { id: p.id.clone() });
        }
    }
    Ok(())
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// Source marker shared by the built-in example parts.
fn builtin_example_source() -> Source {
    Source::Example {
        note: "Illustrative values for demos and tests; not taken from any datasheet.".into(),
    }
}

/// The freewheeling diode of the E_on test, without a second energy.
pub(crate) fn measured_with(diode: FreewheelKind) -> FreewheelData {
    FreewheelData {
        e_on_diode: Some(diode),
        ..Default::default()
    }
}

/// The built-in library: example parts, then real parts with their datasheet as source.
///
/// Example parts: the maximum junction temperatures (`t_j_max`) are example
/// values of the usual rating of each technology (175 °C for Si and SiC MOSFETs, 150 °C for
/// GaN HEMTs), not taken from any datasheet.
pub fn builtin() -> Vec<Switch> {
    let mut v = vec![
        Switch {
            id: "example-si-100v".into(),
            description: "Generic 100 V silicon MOSFET (example values)".into(),
            technology: "Si MOSFET".into(),
            v_ds_max: 100.0,
            electrical: MosfetParams {
                r_ds_on_25: 4.0e-3,
                r_ds_on_tc: 0.007,
                e_on_ref: 60e-6,
                e_off_ref: 40e-6,
                i_ref: 50.0,
                v_ref: 50.0,
                e_on_tc: 0.0,
                e_off_tc: 0.0,
                freewheel: measured_with(FreewheelKind::WithRecovery),
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.15, tau: 2e-4 },
                    FosterElement { r: 0.35, tau: 5e-3 },
                ],
            },
            t_j_max: Some(175.0),
            source: builtin_example_source(),
        },
        Switch {
            id: "example-sic-1200v".into(),
            description: "Generic 1200 V SiC MOSFET (example values)".into(),
            technology: "SiC MOSFET".into(),
            v_ds_max: 1200.0,
            electrical: MosfetParams {
                r_ds_on_25: 25e-3,
                r_ds_on_tc: 0.004,
                e_on_ref: 500e-6,
                e_off_ref: 150e-6,
                i_ref: 40.0,
                v_ref: 800.0,
                e_on_tc: 0.0,
                e_off_tc: 0.0,
                freewheel: FreewheelData {
                    e_on_diode: Some(FreewheelKind::WithRecovery),
                    e_on_other: Some(TurnOnEnergy {
                        e_ref: 280e-6,
                        tc: 0.0,
                    }),
                    recovery_free: false,
                },
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.10, tau: 5e-4 },
                    FosterElement { r: 0.25, tau: 1e-2 },
                ],
            },
            t_j_max: Some(175.0),
            source: builtin_example_source(),
        },
        Switch {
            id: "example-gan-650v".into(),
            description: "Generic 650 V GaN HEMT (example values)".into(),
            technology: "GaN HEMT".into(),
            v_ds_max: 650.0,
            electrical: MosfetParams {
                r_ds_on_25: 50e-3,
                r_ds_on_tc: 0.010,
                e_on_ref: 15e-6,
                e_off_ref: 5e-6,
                i_ref: 15.0,
                v_ref: 400.0,
                e_on_tc: 0.0,
                e_off_tc: 0.0,
                freewheel: FreewheelData {
                    recovery_free: true,
                    ..measured_with(FreewheelKind::WithoutRecovery)
                },
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.20, tau: 1e-4 },
                    FosterElement { r: 0.40, tau: 3e-3 },
                ],
            },
            t_j_max: Some(150.0),
            source: builtin_example_source(),
        },
    ];
    v.extend(parts::switches());
    v
}

/// Finds a part in the built-in library by id.
pub fn find(id: &str) -> Option<Switch> {
    builtin().into_iter().find(|s| s.id == id)
}

/// The built-in example IGBT records (illustrative values, not from any datasheet).
///
/// - `example-igbt-1200v`: 1200 V / 150 A module position with the inline device data of the
///   reference case `tests/reference/topology/b6-spwm-igbt` (on-state and energies at
///   T_j = 125 °C, no temperature coefficients, linear energy scaling).
/// - `example-igbt-1200v-100a`: 1200 V / 100 A discrete with temperature coefficients,
///   SEMIKRON-type energy scaling (typical exponents from Wintrich et al., *Application Manual
///   Power Semiconductors*, 2nd ed., 2015, section 3.3) and sampled E_on/E_off tables that follow
///   the same scaling law at the grid points (same values as the generic example in the
///   `jouleon_core::losses::igbt` unit tests).
/// - `example-igbt-sic-diode-1200v`: 1200 V / 40 A discrete whose diode is a SiC Schottky diode without
///   reverse recovery, e.g. as the rectifier of a boost converter.
///
/// Maximum junction temperatures (`t_j_max`, example values, not from a datasheet): 150 °C for
/// the module position, 175 °C for the discretes.
pub fn builtin_igbts() -> Vec<IgbtRecord> {
    vec![
        IgbtRecord {
            id: "example-igbt-1200v".into(),
            description: "Generic 1200 V / 150 A IGBT module position with antiparallel diode \
                          (example values of the B6 reference case)"
                .into(),
            technology: "Si IGBT".into(),
            package: IgbtPackage::Module,
            v_ces_max: 1200.0,
            i_c_nom: 150.0,
            igbt: IgbtChip {
                on_state: LinearOnState {
                    t_j_ref: 125.0,
                    v_0_ref: 0.8,
                    v_0_tc: 0.0,
                    r_ref: 0.008,
                    r_tc: 0.0,
                },
                switching: Some(IgbtSwitching {
                    e_on_ref: 6e-3,
                    e_off_ref: 8e-3,
                    scaling: EnergyScaling::linear(150.0, 600.0, 125.0),
                }),
                e_on_table: None,
                e_off_table: None,
                r_g_on: None,
                r_g_off: None,
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.02, tau: 1e-3 },
                        FosterElement { r: 0.06, tau: 2e-2 },
                        FosterElement { r: 0.04, tau: 1e-1 },
                    ],
                },
            },
            diode: DiodeChip {
                on_state: LinearOnState {
                    t_j_ref: 125.0,
                    v_0_ref: 0.9,
                    v_0_tc: 0.0,
                    r_ref: 0.006,
                    r_tc: 0.0,
                },
                recovery: Some(DiodeRecovery {
                    e_rec_ref: 4e-3,
                    scaling: EnergyScaling::linear(150.0, 600.0, 125.0),
                }),
                recovery_free: false,
                e_rec_table: None,
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.04, tau: 1e-3 },
                        FosterElement { r: 0.10, tau: 2e-2 },
                        FosterElement { r: 0.06, tau: 1e-1 },
                    ],
                },
            },
            t_j_max: Some(150.0),
            source: builtin_example_source(),
        },
        IgbtRecord {
            id: "example-igbt-1200v-100a".into(),
            description: "Generic 1200 V / 100 A discrete IGBT with co-packed diode \
                          (example values)"
                .into(),
            technology: "Si IGBT".into(),
            package: IgbtPackage::Discrete,
            v_ces_max: 1200.0,
            i_c_nom: 100.0,
            igbt: IgbtChip {
                on_state: LinearOnState {
                    t_j_ref: 25.0,
                    v_0_ref: 0.8,
                    v_0_tc: -1e-3,
                    r_ref: 0.010,
                    r_tc: 0.004,
                },
                switching: Some(IgbtSwitching {
                    e_on_ref: 2e-3,
                    e_off_ref: 3e-3,
                    scaling: EnergyScaling {
                        i_ref: 100.0,
                        v_ref: 600.0,
                        t_j_ref: 125.0,
                        k_i: 1.0,
                        k_v: 1.4,
                        tc_e: 0.003,
                    },
                }),
                // E(I, 600 V, T_j) = E_ref · I/100 A · (1 + 0.003/K · (T_j − 125 °C)),
                // i.e. factor 0.7 at 25 °C; grid starts at the origin.
                e_on_table: Some(SwitchingEnergyTable {
                    currents: vec![0.0, 50.0, 100.0, 150.0],
                    voltages: vec![600.0],
                    temperatures: vec![25.0, 125.0],
                    energies: vec![
                        0.0, 0.7e-3, 1.4e-3, 2.1e-3, // 25 °C
                        0.0, 1.0e-3, 2.0e-3, 3.0e-3, // 125 °C
                    ],
                }),
                e_off_table: Some(SwitchingEnergyTable {
                    currents: vec![0.0, 50.0, 100.0, 150.0],
                    voltages: vec![600.0],
                    temperatures: vec![25.0, 125.0],
                    energies: vec![
                        0.0, 1.05e-3, 2.1e-3, 3.15e-3, // 25 °C
                        0.0, 1.5e-3, 3.0e-3, 4.5e-3, // 125 °C
                    ],
                }),
                r_g_on: Some(5.0),
                r_g_off: Some(5.0),
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.05, tau: 5e-4 },
                        FosterElement { r: 0.15, tau: 5e-3 },
                        FosterElement { r: 0.10, tau: 5e-2 },
                    ],
                },
            },
            diode: DiodeChip {
                on_state: LinearOnState {
                    t_j_ref: 25.0,
                    v_0_ref: 1.0,
                    v_0_tc: -2e-3,
                    r_ref: 0.008,
                    r_tc: 0.002,
                },
                recovery: Some(DiodeRecovery {
                    e_rec_ref: 1e-3,
                    scaling: EnergyScaling {
                        i_ref: 100.0,
                        v_ref: 600.0,
                        t_j_ref: 125.0,
                        k_i: 0.6,
                        k_v: 0.6,
                        tc_e: 0.006,
                    },
                }),
                recovery_free: false,
                e_rec_table: None,
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.10, tau: 5e-4 },
                        FosterElement { r: 0.25, tau: 5e-3 },
                        FosterElement { r: 0.15, tau: 5e-2 },
                    ],
                },
            },
            t_j_max: Some(175.0),
            source: builtin_example_source(),
        },
        IgbtRecord {
            id: "example-igbt-sic-diode-1200v".into(),
            description: "Generic 1200 V / 40 A discrete IGBT with co-packed SiC Schottky diode \
                          (example values)"
                .into(),
            technology: "Si IGBT, SiC Schottky diode".into(),
            package: IgbtPackage::Discrete,
            v_ces_max: 1200.0,
            i_c_nom: 40.0,
            igbt: IgbtChip {
                on_state: LinearOnState {
                    t_j_ref: 25.0,
                    v_0_ref: 0.9,
                    v_0_tc: -1e-3,
                    r_ref: 0.025,
                    r_tc: 0.004,
                },
                switching: Some(IgbtSwitching {
                    e_on_ref: 0.8e-3,
                    e_off_ref: 1.5e-3,
                    scaling: EnergyScaling::linear(40.0, 600.0, 125.0),
                }),
                e_on_table: None,
                e_off_table: None,
                r_g_on: None,
                r_g_off: None,
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.10, tau: 5e-4 },
                        FosterElement { r: 0.30, tau: 1e-2 },
                    ],
                },
            },
            diode: DiodeChip {
                // SiC Schottky: the forward voltage rises with the temperature at the rated current.
                on_state: LinearOnState {
                    t_j_ref: 25.0,
                    v_0_ref: 0.95,
                    v_0_tc: -1.2e-3,
                    r_ref: 0.016,
                    r_tc: 0.007,
                },
                recovery: None,
                recovery_free: true,
                e_rec_table: None,
                z_th_jc: Foster {
                    elements: vec![
                        FosterElement { r: 0.15, tau: 5e-4 },
                        FosterElement { r: 0.35, tau: 1e-2 },
                    ],
                },
            },
            t_j_max: Some(175.0),
            source: builtin_example_source(),
        },
    ]
}

/// Finds an IGBT record in the built-in library by id.
pub fn find_igbt(id: &str) -> Option<IgbtRecord> {
    builtin_igbts().into_iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_findable() {
        let lib = builtin();
        for s in &lib {
            assert_eq!(lib.iter().filter(|o| o.id == s.id).count(), 1);
            assert!(find(&s.id).is_some());
            assert!(s.z_th_jc.r_th() > 0.0);
        }
    }

    #[test]
    fn builtin_ids_are_unique_across_device_classes() {
        let lib = Library {
            parts: builtin(),
            igbts: builtin_igbts(),
        };
        validate_library(&lib).unwrap();
        for r in &lib.igbts {
            assert!(find_igbt(&r.id).is_some());
            assert!(find(&r.id).is_none());
        }
    }

    #[test]
    fn builtin_parts_are_examples_or_name_their_datasheet() {
        let lib = builtin();
        validate_all(&lib).unwrap();
        // The library has real parts, too: they name their datasheet.
        for s in &lib {
            assert_eq!(is_example_id(&s.id), s.is_example(), "{}", s.id);
            assert_eq!(s.source.datasheet().is_none(), s.is_example(), "{}", s.id);
        }
        assert!(lib.iter().any(|s| s.is_example()));
    }

    fn datasheet_ref() -> DatasheetRef {
        DatasheetRef {
            title: "Fictional test datasheet".into(),
            manufacturer: "Fictional Test Manufacturer".into(),
            document_number: Some("FTM-0001".into()),
            revision: "Rev. 1.0".into(),
            page: "p. 3 Tab. 2".into(),
            url: None,
            extracted_by: ExtractedBy::Manual { by: "test".into() },
        }
    }

    /// A non-example record with a datasheet source. The part number and source are fictional
    /// test fixtures, not a real part.
    fn fixture_datasheet_part() -> Switch {
        Switch {
            id: "fixture-fictional-001".into(),
            description: "Fictional part for provenance tests".into(),
            source: Source::Datasheet(datasheet_ref()),
            ..builtin().remove(0)
        }
    }

    #[test]
    fn datasheet_part_with_full_reference_is_valid() {
        fixture_datasheet_part().validate().unwrap();
    }

    #[test]
    fn example_part_must_not_claim_datasheet() {
        let mut s = builtin().remove(0);
        s.source = Source::Datasheet(datasheet_ref());
        assert_eq!(
            s.validate(),
            Err(LibraryError::ExampleClaimsDatasheet { id: s.id.clone() })
        );
        // The prefix check is case-insensitive.
        s.id = "Example-sneaky".into();
        assert!(matches!(
            s.validate(),
            Err(LibraryError::ExampleClaimsDatasheet { .. })
        ));
    }

    #[test]
    fn example_source_requires_example_id_and_description() {
        let mut s = fixture_datasheet_part();
        s.source = builtin_example_source();
        assert_eq!(
            s.validate(),
            Err(LibraryError::ExampleNotNamedAsExample { id: s.id.clone() })
        );

        let mut s = builtin().remove(0);
        s.description = "Generic 100 V silicon MOSFET".into();
        assert_eq!(
            s.validate(),
            Err(LibraryError::ExampleDescriptionMissingMarker { id: s.id.clone() })
        );
    }

    #[test]
    fn blank_datasheet_fields_are_rejected() {
        type Mutate = fn(&mut DatasheetRef);
        let cases: [(&str, Mutate); 6] = [
            ("source.title", |d| d.title = " ".into()),
            ("source.manufacturer", |d| d.manufacturer = String::new()),
            ("source.revision", |d| d.revision = "\t".into()),
            ("source.page", |d| d.page = String::new()),
            ("source.document_number", |d| {
                d.document_number = Some(String::new())
            }),
            ("source.extracted_by.reviewer", |d| {
                d.extracted_by = ExtractedBy::AiImport {
                    reviewer: " ".into(),
                }
            }),
        ];
        for (field, mutate) in cases {
            let mut s = fixture_datasheet_part();
            if let Source::Datasheet(d) = &mut s.source {
                mutate(d);
            }
            assert_eq!(
                s.validate(),
                Err(LibraryError::EmptyField {
                    id: s.id.clone(),
                    field
                }),
                "{field}"
            );
        }
    }

    #[test]
    fn ai_import_with_reviewer_is_valid() {
        let mut s = fixture_datasheet_part();
        if let Source::Datasheet(d) = &mut s.source {
            d.extracted_by = ExtractedBy::AiImport {
                reviewer: "reviewer".into(),
            };
        }
        s.validate().unwrap();
    }

    #[test]
    fn blank_id_and_description_are_rejected() {
        let mut s = builtin().remove(0);
        s.id = " ".into();
        assert!(matches!(
            s.validate(),
            Err(LibraryError::EmptyField { field: "id", .. })
        ));
        let mut s = builtin().remove(0);
        s.description = String::new();
        assert!(matches!(
            s.validate(),
            Err(LibraryError::EmptyField {
                field: "description",
                ..
            })
        ));
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut lib = builtin();
        lib.push(lib[0].clone());
        assert_eq!(
            validate_all(&lib),
            Err(LibraryError::DuplicateId {
                id: lib[0].id.clone()
            })
        );
    }
}
