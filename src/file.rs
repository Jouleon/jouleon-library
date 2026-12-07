//! Library file format (JSON) for importing and exporting records.
//!
//! ```json
//! {
//!   "format_version": 3,
//!   "parts": [ { "id": "...", ..., "source": { "kind": "example" } } ],
//!   "igbts": [ { "id": "...", "igbt": { ... }, "diode": { ... }, "source": { ... } } ]
//! }
//! ```
//!
//! Versions:
//!
//! - **1**: `parts` (MOSFET-like [`Switch`] records) only.
//! - **2**: adds the optional list `igbts` ([`IgbtRecord`]). `parts` is unchanged.
//!   Migration v1 → v2: `igbts` is empty. An `igbts` key in a version-1 file is an error
//!   ([`LibraryError::Parse`]): dropping it silently would lose sourced records on the next save.
//! - **3** (current, v2.7.0): adds the optional field `t_j_max` (maximum junction temperature in
//!   °C) to `parts` and `igbts` records. Migration v2 → v3: no record states a T_j,max (no
//!   limit check until the user adds it).
//!
//! Reading is strict: `format_version` must be supported, every record must have a `source`, and
//! all records must pass [`validate_library`]. Unknown extra fields are ignored (forward
//! compatibility). Writing validates first, so an invalid record is never written.
//!
//! Any change to the serialised shape bumps [`FORMAT_VERSION`] and adds a migration plus a test
//! that reads a stored file of the previous version (`tests/data/`).

use crate::datasheet::LibraryRecord;
use crate::{validate_all, IgbtRecord, LibraryError, Switch};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

/// Current library file format version (written by [`write_library`] / [`to_json`]).
pub const FORMAT_VERSION: u32 = 3;

/// Oldest format version that can still be read (migrated on load).
const OLDEST_READABLE_VERSION: u64 = 1;

/// Contents of a library file, all device classes.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Library {
    /// MOSFET-like switches (file key `parts`).
    pub parts: Vec<Switch>,
    /// IGBT switch positions with antiparallel diode (file key `igbts`, format version ≥ 2).
    pub igbts: Vec<IgbtRecord>,
}

impl Library {
    /// `true` when the library holds no record of any device class.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.igbts.is_empty()
    }

    /// The record with this id (MOSFET-like `parts` first, then `igbts`), cloned; `None` if
    /// no record has it. Ids are unique across both lists in a validated library
    /// ([`validate_library`]).
    pub fn record(&self, id: &str) -> Option<LibraryRecord> {
        if let Some(s) = self.parts.iter().find(|s| s.id == id) {
            return Some(LibraryRecord::Mosfet(s.clone()));
        }
        self.igbts
            .iter()
            .find(|r| r.id == id)
            .map(|r| LibraryRecord::Igbt(r.clone()))
    }
}

#[derive(Serialize)]
struct FileOut<'a> {
    format_version: u32,
    #[serde(flatten)]
    library: &'a Library,
}

/// Validates every record of every device class and checks that ids are unique across all of
/// them (a MOSFET and an IGBT record must not share an id).
pub fn validate_library(lib: &Library) -> Result<(), LibraryError> {
    validate_all(&lib.parts)?;
    let mut seen: std::collections::HashSet<&str> =
        lib.parts.iter().map(|p| p.id.as_str()).collect();
    for r in &lib.igbts {
        r.validate()?;
        if !seen.insert(r.id.as_str()) {
            return Err(LibraryError::DuplicateId { id: r.id.clone() });
        }
    }
    Ok(())
}

/// Deserialises the records of one list. `missing_source` builds the error for a record without
/// `source` (or `source: null`) from its index and id.
fn read_list<T: DeserializeOwned>(
    obj: &Map<String, Value>,
    key: &str,
    required: bool,
    missing_source: impl Fn(usize, Option<String>) -> LibraryError,
) -> Result<Vec<T>, LibraryError> {
    let list = match obj.get(key) {
        Some(v) => v
            .as_array()
            .ok_or_else(|| LibraryError::Parse(format!("`{key}` must be an array")))?,
        None if required => return Err(LibraryError::Parse(format!("missing field `{key}`"))),
        None => return Ok(Vec::new()),
    };
    let mut out = Vec::with_capacity(list.len());
    for (index, rec) in list.iter().enumerate() {
        let id = rec.get("id").and_then(Value::as_str).map(str::to_owned);
        if matches!(rec.get("source"), None | Some(Value::Null)) {
            return Err(missing_source(index, id));
        }
        let parsed: T = serde_json::from_value(rec.clone()).map_err(|e| {
            let name = id.as_deref().unwrap_or("?");
            LibraryError::Parse(format!("{key} {index} ({name}): {e}"))
        })?;
        out.push(parsed);
    }
    Ok(out)
}

/// Parses, migrates (v1 → current) and validates a library file with all device classes.
///
/// Errors: [`LibraryError::Parse`] for malformed JSON or wrong types,
/// [`LibraryError::UnsupportedFormatVersion`], [`LibraryError::MissingSource`] for a `parts`
/// record and [`LibraryError::MissingSourceInList`] for an `igbts` record without `source`, and
/// every error of [`validate_library`].
pub fn read_library(json: &str) -> Result<Library, LibraryError> {
    let root: Value = serde_json::from_str(json).map_err(|e| LibraryError::Parse(e.to_string()))?;
    let obj = root
        .as_object()
        .ok_or_else(|| LibraryError::Parse("top level must be an object".into()))?;

    let version = obj
        .get("format_version")
        .ok_or_else(|| LibraryError::Parse("missing field `format_version`".into()))?
        .as_u64()
        .ok_or_else(|| {
            LibraryError::Parse("`format_version` must be a non-negative integer".into())
        })?;
    if !(OLDEST_READABLE_VERSION..=u64::from(FORMAT_VERSION)).contains(&version) {
        return Err(LibraryError::UnsupportedFormatVersion {
            found: version,
            supported: FORMAT_VERSION,
        });
    }

    let parts = read_list(obj, "parts", true, |index, id| {
        LibraryError::MissingSource { index, id }
    })?;
    let igbts = if version >= 2 {
        read_list(obj, "igbts", false, |index, id| {
            LibraryError::MissingSourceInList {
                list: "igbts",
                index,
                id,
            }
        })?
    } else {
        // v1 → v2 migration: no IGBT records. A v1 file cannot legitimately contain `igbts`
        // (hand edit or broken writer); refuse it instead of losing the records on re-save.
        if obj.contains_key("igbts") {
            return Err(LibraryError::Parse(
                "`igbts` requires format_version >= 2; set format_version to 2 to keep these records"
                    .to_string(),
            ));
        }
        Vec::new()
    };
    let lib = Library { parts, igbts };
    validate_library(&lib)?;
    Ok(lib)
}

/// Parses and validates a library file and returns its MOSFET-like `parts`.
///
/// The whole file is validated (including `igbts`); use [`read_library`] to get all device
/// classes. Errors: as [`read_library`].
pub fn from_json(json: &str) -> Result<Vec<Switch>, LibraryError> {
    read_library(json).map(|lib| lib.parts)
}

/// Validates all records and writes them as a library file of version [`FORMAT_VERSION`].
pub fn write_library(lib: &Library) -> Result<String, LibraryError> {
    validate_library(lib)?;
    serde_json::to_string_pretty(&FileOut {
        format_version: FORMAT_VERSION,
        library: lib,
    })
    .map_err(|e| LibraryError::Parse(e.to_string()))
}

/// Validates the records and writes them as a library file of version [`FORMAT_VERSION`] with
/// an empty `igbts` list.
pub fn to_json(parts: &[Switch]) -> Result<String, LibraryError> {
    write_library(&Library {
        parts: parts.to_vec(),
        igbts: Vec::new(),
    })
}
