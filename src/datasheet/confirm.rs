//! Building a library record from a candidate the user has confirmed.

use std::collections::BTreeMap;

use jouleon_core::losses::{EnergyScaling, FreewheelData, MosfetParams};
use jouleon_core::thermal::{Foster, FosterElement};
use serde::{Deserialize, Serialize};

use super::keys::{FieldKey, Requirement};
use super::{check_range, DatasheetCandidate, DatasheetError, DeviceKind, Origin};
use crate::{
    validate_library, DatasheetRef, DiodeChip, DiodeRecovery, ExtractedBy, IgbtChip, IgbtPackage,
    IgbtRecord, IgbtSwitching, Library, LinearOnState, Source, Switch,
};

/// What the user adds in the import dialog besides the values: the record's identity and the
/// reviewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfirmInput {
    /// Library id of the new record (unique; must not start with `example-`, because the record
    /// cites a datasheet).
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Technology, e.g. "SiC MOSFET", "Si IGBT (trench field-stop)".
    pub technology: String,
    /// Package of an IGBT record (required for [`DeviceKind::Igbt`], ignored for MOSFETs).
    #[serde(default)]
    pub package: Option<IgbtPackage>,
    /// Freewheeling device of the E_on test of a MOSFET, read from its test circuit or conditions, a second E_on
    /// at the same test point and whether the part has a recovery. For an IGBT only `recovery_free` counts: its
    /// antiparallel diode is a SiC Schottky diode (then without E_rec). Default: nothing stated.
    #[serde(default)]
    pub freewheel: FreewheelData,
    /// Name or handle of the person who checked the values. Required (not blank).
    pub reviewer: String,
    /// Where the datasheet was obtained, if known.
    #[serde(default)]
    pub url: Option<String>,
}

/// A record built by [`confirm`], ready to be added to a [`Library`].
///
/// Serialised internally tagged: `{"kind": "mosfet", ...Switch}` or `{"kind": "igbt",
/// ...IgbtRecord}`.
// One record per confirmation, never stored in bulk: boxing the larger variant buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LibraryRecord {
    /// MOSFET-like switch (goes to [`Library::parts`]).
    Mosfet(Switch),
    /// IGBT switch position (goes to [`Library::igbts`]).
    Igbt(IgbtRecord),
}

impl LibraryRecord {
    /// The record's id.
    pub fn id(&self) -> &str {
        match self {
            LibraryRecord::Mosfet(s) => &s.id,
            LibraryRecord::Igbt(r) => &r.id,
        }
    }

    /// Appends the record to the matching list of `lib`. Does not validate; use
    /// [`validate_library`] (or [`crate::write_library`]) afterwards, which also checks that
    /// the id is unique.
    pub fn add_to(self, lib: &mut Library) {
        match self {
            LibraryRecord::Mosfet(s) => lib.parts.push(s),
            LibraryRecord::Igbt(r) => lib.igbts.push(r),
        }
    }
}

/// Builds a [`Switch`] (MOSFET) or [`IgbtRecord`] (IGBT) from a reviewed candidate.
///
/// Refuses ([`DatasheetError::Incomplete`]) as long as a value the record needs is missing or
/// any value it stores is still [`super::FieldStatus::Unconfirmed`]. Information-only values
/// (e.g. Q_g) are neither required nor stored. Further checks: no key twice, every value inside
/// its plausible range, every value from the document with page and quote, R_DS(on) (25 °C)
/// not measured at another T_j, the IGBT package given. The record is validated with
/// [`validate_library`] (provenance rules, value ranges).
///
/// Mapping:
///
/// - MOSFET: `v_ds_max`, `r_ds_on_25`, `r_ds_on_tc`, `e_on_ref`, `e_off_ref`,
///   `i_ref`/`v_ref` = switching test current/voltage; Z_th(j-c) = one Foster element
///   (R_th(j-c), τ).
/// - IGBT: `v_ces_max`, `i_c_nom`; on-state fits of IGBT and diode; `switching` and `recovery`
///   only when their energies are given (test point shared, scaling exponents and temperature
///   coefficient as entered); `r_g_on` = `r_g_off` = R_G of the energy test; Z_th(j-c) of IGBT
///   and diode as one Foster element each.
///
/// Source: [`Source::Datasheet`] with the candidate's title, manufacturer, document number and
/// revision; `page` lists the page of every stored value (`"p. 2: R_DS(on) (25 °C); p. 3:
/// E_on, E_off; user input: τ_th(j-c)"`). `extracted_by` is [`ExtractedBy::AiImport`] with the
/// reviewer when any stored value was extracted automatically (heuristic or assistant), else
/// [`ExtractedBy::Manual`]. The library file format is unchanged: quotes and conditions stay in
/// the candidate.
pub fn confirm(
    candidate: &DatasheetCandidate,
    input: &ConfirmInput,
) -> Result<LibraryRecord, DatasheetError> {
    let kind = candidate.device_kind;
    if input.reviewer.trim().is_empty() {
        return Err(DatasheetError::Inconsistent(
            "the reviewer who checked the values must be named".into(),
        ));
    }
    for (i, f) in candidate.fields.iter().enumerate() {
        if candidate.fields[..i].iter().any(|g| g.key == f.key) {
            return Err(DatasheetError::DuplicateKey { key: f.key });
        }
        if f.key.spec().requirement(kind) == Requirement::NotApplicable {
            return Err(DatasheetError::NotApplicable {
                key: f.key,
                device_kind: kind,
            });
        }
        check_range(f.key, f.value_si)?;
        if f.origin != Origin::User && (f.page.is_none_or(|p| p == 0) || f.quote.trim().is_empty())
        {
            return Err(DatasheetError::MissingProvenance { key: f.key });
        }
    }
    let mut missing = Vec::new();
    let mut unconfirmed = Vec::new();
    for key in FieldKey::all() {
        let (required, stored) = candidate.role(key);
        match candidate.field(key) {
            None if required => missing.push(key),
            Some(f) if stored && !f.status.is_confirmed() => unconfirmed.push(key),
            _ => {}
        }
    }
    if !missing.is_empty() || !unconfirmed.is_empty() {
        return Err(DatasheetError::Incomplete {
            missing,
            unconfirmed,
        });
    }
    if let Some(t) = candidate.field(FieldKey::RDsOn25).and_then(|f| {
        f.conditions
            .iter()
            .find(|c| c.unit_si == "°C" && is_tj(&c.symbol))
    }) {
        if (t.value_si - 25.0).abs() > 0.5 {
            return Err(DatasheetError::Inconsistent(format!(
                "r_ds_on_25 was measured at {} = {} °C, not at 25 °C",
                t.symbol, t.value_si
            )));
        }
    }
    let source = source(candidate, input);
    let v = |k: FieldKey| candidate.field(k).map_or(f64::NAN, |f| f.value_si);
    let opt = |k: FieldKey| candidate.role(k).1.then(|| candidate.field(k)).flatten();
    let foster = |r: FieldKey, tau: FieldKey| Foster {
        elements: vec![FosterElement {
            r: v(r),
            tau: v(tau),
        }],
    };
    let record = match kind {
        DeviceKind::Mosfet => LibraryRecord::Mosfet(Switch {
            id: input.id.clone(),
            description: input.description.clone(),
            technology: input.technology.clone(),
            v_ds_max: v(FieldKey::VDsMax),
            electrical: MosfetParams {
                r_ds_on_25: v(FieldKey::RDsOn25),
                r_ds_on_tc: v(FieldKey::RDsOnTc),
                e_on_ref: v(FieldKey::EOn),
                e_off_ref: v(FieldKey::EOff),
                i_ref: v(FieldKey::ETestCurrent),
                v_ref: v(FieldKey::ETestVoltage),
                e_on_tc: 0.0,
                e_off_tc: 0.0,
                freewheel: input.freewheel,
            },
            z_th_jc: foster(FieldKey::RThJc, FieldKey::TauThJc),
            // T_j,max is not extracted from datasheets yet; the user can add it to the record.
            t_j_max: None,
            source,
        }),
        DeviceKind::Igbt => {
            let package = input.package.ok_or_else(|| {
                DatasheetError::Inconsistent(
                    "an IGBT record needs its package (discrete or module)".into(),
                )
            })?;
            let scaling = |k_i, k_v, tc| EnergyScaling {
                i_ref: v(FieldKey::ETestCurrent),
                v_ref: v(FieldKey::ETestVoltage),
                t_j_ref: v(FieldKey::ETestTJ),
                k_i: v(k_i),
                k_v: v(k_v),
                tc_e: v(tc),
            };
            let r_g = opt(FieldKey::ETestRG).map(|f| f.value_si);
            LibraryRecord::Igbt(IgbtRecord {
                id: input.id.clone(),
                description: input.description.clone(),
                technology: input.technology.clone(),
                package,
                v_ces_max: v(FieldKey::VCesMax),
                i_c_nom: v(FieldKey::ICNom),
                igbt: IgbtChip {
                    on_state: LinearOnState {
                        t_j_ref: v(FieldKey::IgbtOnTJRef),
                        v_0_ref: v(FieldKey::IgbtVCe0),
                        v_0_tc: v(FieldKey::IgbtVCe0Tc),
                        r_ref: v(FieldKey::IgbtRCe),
                        r_tc: v(FieldKey::IgbtRCeTc),
                    },
                    switching: opt(FieldKey::EOn).map(|_| IgbtSwitching {
                        e_on_ref: v(FieldKey::EOn),
                        e_off_ref: v(FieldKey::EOff),
                        scaling: scaling(FieldKey::IgbtEKI, FieldKey::IgbtEKV, FieldKey::IgbtETc),
                    }),
                    e_on_table: None,
                    e_off_table: None,
                    r_g_on: r_g,
                    r_g_off: r_g,
                    z_th_jc: foster(FieldKey::RThJc, FieldKey::TauThJc),
                },
                diode: DiodeChip {
                    on_state: LinearOnState {
                        t_j_ref: v(FieldKey::DiodeOnTJRef),
                        v_0_ref: v(FieldKey::DiodeVF0),
                        v_0_tc: v(FieldKey::DiodeVF0Tc),
                        r_ref: v(FieldKey::DiodeRF),
                        r_tc: v(FieldKey::DiodeRFTc),
                    },
                    recovery: opt(FieldKey::ERec).map(|_| DiodeRecovery {
                        e_rec_ref: v(FieldKey::ERec),
                        scaling: scaling(
                            FieldKey::DiodeEKI,
                            FieldKey::DiodeEKV,
                            FieldKey::DiodeETc,
                        ),
                    }),
                    recovery_free: input.freewheel.recovery_free,
                    e_rec_table: None,
                    z_th_jc: foster(FieldKey::RThJcDiode, FieldKey::TauThJcDiode),
                },
                t_j_max: None,
                source,
            })
        }
    };
    let mut lib = Library::default();
    record.clone().add_to(&mut lib);
    validate_library(&lib)?;
    Ok(record)
}

fn is_tj(symbol: &str) -> bool {
    let s: String = symbol
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    matches!(s.as_str(), "tj" | "tvj" | "tvjop")
}

/// Names of what `data` states, for the source text of a record: these values are typed in, not extracted.
pub fn freewheel_entries(data: &FreewheelData) -> Vec<&'static str> {
    [
        (data.e_on_diode.is_some(), "freewheeling diode of E_on"),
        (data.e_on_other.is_some(), "E_on (other diode)"),
        (data.recovery_free, "no reverse recovery"),
    ]
    .into_iter()
    .filter_map(|(stated, name)| stated.then_some(name))
    .collect()
}

/// Datasheet source with the page of every stored value.
fn source(c: &DatasheetCandidate, input: &ConfirmInput) -> Source {
    let mut by_page: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    let mut user: Vec<&str> = Vec::new();
    let mut automatic = false;
    for f in &c.fields {
        if !c.role(f.key).1 {
            continue;
        }
        let symbol = f.key.spec().symbol;
        match (f.origin, f.page) {
            (Origin::User, None) => user.push(symbol),
            (origin, Some(p)) => {
                automatic |= origin != Origin::User;
                by_page.entry(p).or_default().push(symbol);
            }
            (_, None) => user.push(symbol),
        }
    }
    user.extend(freewheel_entries(&match c.device_kind {
        DeviceKind::Mosfet => input.freewheel,
        DeviceKind::Igbt => FreewheelData {
            recovery_free: input.freewheel.recovery_free,
            ..FreewheelData::default()
        },
    }));
    let mut parts: Vec<String> = by_page
        .iter()
        .map(|(p, keys)| format!("p. {p}: {}", keys.join(", ")))
        .collect();
    if !user.is_empty() {
        parts.push(format!("user input: {}", user.join(", ")));
    }
    let reviewer = input.reviewer.clone();
    Source::Datasheet(DatasheetRef {
        title: c.document_title.clone(),
        manufacturer: c.manufacturer.clone(),
        document_number: c.document_number.clone(),
        revision: c.revision.clone(),
        page: parts.join("; "),
        url: input.url.clone(),
        extracted_by: if automatic {
            ExtractedBy::AiImport { reviewer }
        } else {
            ExtractedBy::Manual { by: reviewer }
        },
    })
}
