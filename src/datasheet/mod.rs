//! Datasheet import with mandatory user confirmation (P6-LIB-01).
//!
//! Flow:
//!
//! 1. [`extract_pages`] (feature `pdf`, default on) turns PDF bytes into one text per page. The
//!    caller reads the file; nothing here touches the file system.
//! 2. [`extract_candidate`] (deterministic heuristics, no model) or the assistant tool
//!    `propose_component` (through [`propose`]) produce a [`DatasheetCandidate`]: every value
//!    with its SI value, unit as printed, test conditions, **page and quote**, origin and status
//!    [`FieldStatus::Unconfirmed`]. [`relevant_excerpt`] cuts the page texts down to the lines
//!    around the known keys for small model context windows.
//! 3. The user checks every value in the import dialog against the datasheet, edits or confirms
//!    it and types the values a datasheet table does not give ([`KeySpec::needs_user_input`],
//!    e.g. temperature coefficients, Foster time constants). [`DatasheetCandidate::checklist`]
//!    lists what is still missing.
//! 4. [`confirm`] builds a [`crate::Switch`] or [`crate::IgbtRecord`] only when every value it
//!    stores is [`FieldStatus::Confirmed`] or [`FieldStatus::Edited`]; otherwise it returns
//!    [`DatasheetError::Incomplete`] with the missing and unconfirmed keys. The record's source
//!    is the datasheet ([`crate::DatasheetRef`]) with the page of every stored value.
//!
//! Nothing in this module writes to a library; saving the confirmed record is the caller's job.
//! Values are never invented: a key that is not found stays missing (AGENTS.md rule 9).

mod checks;
mod confirm;
mod excerpt;
#[cfg(all(test, feature = "pdf"))]
mod fixture;
mod heuristic;
mod keys;
#[cfg(feature = "pdf")]
mod pdf;
mod propose;
#[cfg(test)]
mod tests;
pub mod units;

pub use checks::{cross_check, Finding, T_EQ_MAX, T_EQ_MIN, V_ON_MAX};
pub use confirm::{confirm, freewheel_entries, ConfirmInput, LibraryRecord};
pub use excerpt::relevant_excerpt;
pub use heuristic::extract_candidate;
pub use keys::{FieldKey, Group, KeySpec, Requirement};
#[cfg(feature = "pdf")]
pub use pdf::{extract_pages, MAX_PDF_BYTES};
pub use propose::{propose, ProposalInput, ProposedCondition, ProposedField, MAX_PROPOSED_FIELDS};

use serde::{Deserialize, Serialize};

use crate::LibraryError;

/// Device class of a candidate, i.e. which record [`confirm`] builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// MOSFET-like switch (Si/SiC MOSFET, GaN HEMT) → [`crate::Switch`].
    Mosfet,
    /// IGBT switch position with antiparallel diode → [`crate::IgbtRecord`].
    Igbt,
}

/// Who produced a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The deterministic extractor ([`extract_candidate`]).
    Heuristic,
    /// The AI assistant (tool `propose_component`).
    Assistant,
    /// Typed in by the user in the import dialog (page optional).
    User,
}

/// Review state of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldStatus {
    /// Proposed, not checked by the user yet. [`confirm`] refuses it.
    Unconfirmed,
    /// Checked by the user and accepted unchanged.
    Confirmed,
    /// Changed or typed in by the user (counts as confirmed).
    Edited,
}

impl FieldStatus {
    /// `true` for [`FieldStatus::Confirmed`] and [`FieldStatus::Edited`].
    pub fn is_confirmed(self) -> bool {
        !matches!(self, FieldStatus::Unconfirmed)
    }
}

/// Which column of a min/typ/max table the value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Statistic {
    /// Minimum column.
    Min,
    /// Typical column.
    Typ,
    /// Maximum column.
    Max,
    /// Single value of a ratings table.
    Rating,
    /// Taken from the test conditions of another row (the `e_test_*` keys).
    Condition,
    /// Not known (single value or ambiguous columns): check in the datasheet.
    Unknown,
}

/// A test condition of a value, e.g. `T_j = 25 °C` or `V_GS = 10 V`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    /// Symbol as printed, without spaces, e.g. `"VGS"`, `"Tj"`, `"diF/dt"`.
    pub symbol: String,
    /// Value in the SI unit `unit_si` (°C for temperatures).
    pub value_si: f64,
    /// SI unit of `value_si` (e.g. `"V"`, `"°C"`, `"A/s"`), empty if the unit was not recognised.
    pub unit_si: String,
    /// Unit as printed in the document.
    pub unit_in_document: String,
}

/// One value of a candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateField {
    /// What the value is.
    pub key: FieldKey,
    /// Value in the SI unit of the key (see [`KeySpec::dimension`]; °C for temperatures).
    pub value_si: f64,
    /// Unit as printed in the document (e.g. `"mΩ"`), or as typed by the user.
    pub unit_in_document: String,
    /// Column of the value in the table.
    pub statistic: Statistic,
    /// Test conditions printed with the value.
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// 1-based page number in the document. Required unless `origin` is [`Origin::User`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// The line of the document the value was read from, verbatim. Required unless `origin`
    /// is [`Origin::User`] (then an optional note on how the value was obtained).
    pub quote: String,
    /// Who produced the value.
    pub origin: Origin,
    /// Review state.
    pub status: FieldStatus,
    /// Remark of the extractor for the reviewer (e.g. ambiguous column), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Values proposed from one datasheet, to be reviewed in the import dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasheetCandidate {
    /// Record class to build.
    pub device_kind: DeviceKind,
    /// Part number as printed (may be empty until the user fills it).
    pub part_number: String,
    /// Manufacturer name (may be empty until the user fills it).
    pub manufacturer: String,
    /// Datasheet title as printed.
    pub document_title: String,
    /// Manufacturer document number, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_number: Option<String>,
    /// Revision or version string as printed (may be empty until the user fills it).
    pub revision: String,
    /// The values, at most one per key.
    pub fields: Vec<CandidateField>,
    /// Remarks of the extractor for the whole document.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Review state of one key in [`DatasheetCandidate::checklist`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistState {
    /// No value yet.
    Missing,
    /// Value present, not confirmed.
    Unconfirmed,
    /// Value confirmed or edited by the user.
    Confirmed,
}

/// One line of the import dialog's checklist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChecklistItem {
    /// The key.
    pub key: FieldKey,
    /// Display symbol, e.g. `"R_DS(on) (25 °C)"`.
    pub symbol: String,
    /// SI unit of the value.
    pub unit_si: String,
    /// `true` if [`confirm`] needs this key for the record as it stands (required, or part of
    /// an active group); `false` for optional and information-only keys.
    pub required: bool,
    /// `true` if the value is stored in the record (required or optional keys); `false` for
    /// information-only keys.
    pub stored: bool,
    /// `true` if a datasheet table does not give the value directly (the user enters it).
    pub needs_user_input: bool,
    /// Current state.
    pub state: ChecklistState,
    /// Help text.
    pub hint: String,
    /// Warnings for the reviewer: cross-check findings ([`cross_check`], e.g. a likely lost
    /// unit prefix) and, for `r_ds_on_25`, a value that is not from the typical column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl DatasheetCandidate {
    /// The value of `key`, if present.
    pub fn field(&self, key: FieldKey) -> Option<&CandidateField> {
        self.fields.iter().find(|f| f.key == key)
    }

    fn field_mut(&mut self, key: FieldKey) -> Option<&mut CandidateField> {
        self.fields.iter_mut().find(|f| f.key == key)
    }

    /// Whether a group of IGBT keys is active (any of its datasheet values is present).
    fn group_active(&self, group: Group) -> bool {
        let has = |k| self.field(k).is_some();
        match group {
            Group::IgbtSwitching => has(FieldKey::EOn) || has(FieldKey::EOff),
            Group::DiodeRecovery => has(FieldKey::ERec),
            Group::AnySwitching => {
                self.group_active(Group::IgbtSwitching) || self.group_active(Group::DiodeRecovery)
            }
        }
    }

    /// `(required, stored)` of `key` for this candidate's device kind and active groups.
    fn role(&self, key: FieldKey) -> (bool, bool) {
        match key.spec().requirement(self.device_kind) {
            Requirement::Required => (true, true),
            Requirement::Optional => (false, true),
            Requirement::InGroup(g) => {
                let active = self.group_active(g);
                (active, active)
            }
            Requirement::Info | Requirement::NotApplicable => (false, false),
        }
    }

    /// Every key that applies to the device kind, with its state. Required keys first, in key
    /// order. This is the list the import dialog shows; [`confirm`] succeeds once every item
    /// with `required` or (`stored` and a value) is [`ChecklistState::Confirmed`].
    pub fn checklist(&self) -> Vec<ChecklistItem> {
        let findings = cross_check(self);
        let mut items: Vec<ChecklistItem> = FieldKey::all()
            .filter(|k| k.spec().requirement(self.device_kind) != Requirement::NotApplicable)
            .map(|k| {
                let s = k.spec();
                let (required, stored) = self.role(k);
                let state = match self.field(k) {
                    None => ChecklistState::Missing,
                    Some(f) if f.status.is_confirmed() => ChecklistState::Confirmed,
                    Some(_) => ChecklistState::Unconfirmed,
                };
                ChecklistItem {
                    key: k,
                    symbol: s.symbol.to_owned(),
                    unit_si: s.dimension.si_unit().to_owned(),
                    required,
                    stored,
                    needs_user_input: s.needs_user_input,
                    state,
                    hint: s.hint.to_owned(),
                    warnings: checks::field_warnings(self, &findings, k),
                }
            })
            .collect();
        items.sort_by_key(|i| !i.required);
        items
    }

    /// Marks the value of `key` as checked by the user. Returns `false` if there is no value.
    pub fn confirm_field(&mut self, key: FieldKey) -> bool {
        match self.field_mut(key) {
            Some(f) => {
                if f.status == FieldStatus::Unconfirmed {
                    f.status = FieldStatus::Confirmed;
                }
                true
            }
            None => false,
        }
    }

    /// Sets the value of `key` as entered by the user (status [`FieldStatus::Edited`]). An
    /// existing value keeps its page and quote (the user corrected a misread value); a new one
    /// gets origin [`Origin::User`], no page and `note` as its quote.
    ///
    /// # Errors
    ///
    /// [`DatasheetError::Implausible`] if `value_si` is not finite or outside the key's range.
    pub fn set_user_value(
        &mut self,
        key: FieldKey,
        value_si: f64,
        unit_in_document: &str,
        note: &str,
    ) -> Result<(), DatasheetError> {
        check_range(key, value_si)?;
        match self.field_mut(key) {
            Some(f) => {
                f.value_si = value_si;
                f.unit_in_document = unit_in_document.to_owned();
                f.status = FieldStatus::Edited;
            }
            None => self.fields.push(CandidateField {
                key,
                value_si,
                unit_in_document: unit_in_document.to_owned(),
                statistic: Statistic::Unknown,
                conditions: Vec::new(),
                page: None,
                quote: note.to_owned(),
                origin: Origin::User,
                status: FieldStatus::Edited,
                note: None,
            }),
        }
        Ok(())
    }
}

/// Checks that `value_si` is finite and inside the plausible range of `key`.
pub(crate) fn check_range(key: FieldKey, value_si: f64) -> Result<(), DatasheetError> {
    let (min, max) = key.spec().range;
    if value_si.is_finite() && value_si >= min && value_si <= max {
        Ok(())
    } else {
        Err(DatasheetError::Implausible {
            key,
            value_si,
            min,
            max,
            unit_si: key.spec().dimension.si_unit(),
        })
    }
}

/// Error of the datasheet import.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DatasheetError {
    /// The PDF could not be read.
    Pdf(String),
    /// A field key is not known. Carries the given name.
    UnknownKey(String),
    /// A key does not exist for the device kind (e.g. `v_ces_max` for a MOSFET).
    NotApplicable {
        /// The key.
        key: FieldKey,
        /// The candidate's device kind.
        device_kind: DeviceKind,
    },
    /// A unit is not a spelling of the key's dimension (or not recognised at all).
    BadUnit {
        /// Key or condition symbol.
        what: String,
        /// The unit as given.
        unit: String,
        /// SI unit of the expected dimension (empty if any known unit would do).
        expected: &'static str,
    },
    /// A value is not finite or outside the plausible range of its key.
    Implausible {
        /// The key.
        key: FieldKey,
        /// The value in SI units.
        value_si: f64,
        /// Lower bound of the plausible range (inclusive).
        min: f64,
        /// Upper bound of the plausible range (inclusive).
        max: f64,
        /// SI unit of value and bounds.
        unit_si: &'static str,
    },
    /// A value from the document has no page (≥ 1) or no quote.
    MissingProvenance {
        /// The key.
        key: FieldKey,
    },
    /// A key occurs more than once in the candidate.
    DuplicateKey {
        /// The key.
        key: FieldKey,
    },
    /// [`confirm`] refused: values the record needs are missing or not confirmed by the user.
    Incomplete {
        /// Keys without a value.
        missing: Vec<FieldKey>,
        /// Keys with a value that the user has not confirmed or edited.
        unconfirmed: Vec<FieldKey>,
    },
    /// Values contradict each other in a way that points to a misread value (see
    /// [`cross_check`]), e.g. a switching energy with a lost µ prefix.
    CrossCheck {
        /// The suspicious value.
        key: FieldKey,
        /// What is wrong.
        message: String,
    },
    /// A proposed value does not occur in its quote.
    ValueNotInQuote {
        /// The key.
        key: FieldKey,
        /// The value as proposed (in the document unit).
        value: f64,
    },
    /// The values contradict each other or the metadata is incomplete.
    Inconsistent(String),
    /// The built record failed the library validation.
    Library(LibraryError),
}

impl std::fmt::Display for DatasheetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = |keys: &[FieldKey]| {
            keys.iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            DatasheetError::Pdf(m) => write!(f, "PDF: {m}"),
            DatasheetError::UnknownKey(k) => write!(
                f,
                "unknown field key {k:?}; known keys: {}",
                list(&FieldKey::all().collect::<Vec<_>>())
            ),
            DatasheetError::NotApplicable { key, device_kind } => {
                write!(f, "{key} does not apply to a {device_kind:?} record")
            }
            DatasheetError::BadUnit {
                what,
                unit,
                expected,
            } => {
                if expected.is_empty() {
                    write!(f, "{what}: unit {unit:?} is not recognised")
                } else {
                    write!(f, "{what}: unit {unit:?} is not a unit of {expected}")
                }
            }
            DatasheetError::Implausible {
                key,
                value_si,
                min,
                max,
                unit_si,
            } => write!(
                f,
                "{key}: {value_si} {unit_si} is outside the plausible range {min} … {max} {unit_si} \
                 (check the unit prefix)"
            ),
            DatasheetError::MissingProvenance { key } => write!(
                f,
                "{key}: a value from the datasheet needs its page (≥ 1) and the quoted line"
            ),
            DatasheetError::DuplicateKey { key } => write!(f, "{key} is given more than once"),
            DatasheetError::Incomplete {
                missing,
                unconfirmed,
            } => {
                write!(f, "the record cannot be built yet")?;
                if !missing.is_empty() {
                    write!(f, "; missing: {}", list(missing))?;
                }
                if !unconfirmed.is_empty() {
                    write!(f, "; not confirmed by the user: {}", list(unconfirmed))?;
                }
                Ok(())
            }
            DatasheetError::CrossCheck { message, .. } => write!(f, "{message}"),
            DatasheetError::ValueNotInQuote { key, value } => write!(
                f,
                "{key}: the number {value} does not occur in the quote; quote the line the value \
                 is printed in"
            ),
            DatasheetError::Inconsistent(m) => write!(f, "{m}"),
            DatasheetError::Library(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DatasheetError {}

impl From<LibraryError> for DatasheetError {
    fn from(e: LibraryError) -> Self {
        DatasheetError::Library(e)
    }
}

impl From<DatasheetError> for jouleon_core::Error {
    /// Maps to [`jouleon_core::Error::InvalidParameter`] with the display text.
    fn from(e: DatasheetError) -> Self {
        jouleon_core::Error::InvalidParameter(e.to_string())
    }
}
