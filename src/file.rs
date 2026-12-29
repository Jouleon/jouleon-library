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
//! - **3** (v2.7.0): adds the optional field `t_j_max` (maximum junction temperature in
//!   °C) to `parts` and `igbts` records. Migration v2 → v3: no record states a T_j,max (no
//!   limit check until the user adds it).
//! - **4** (v3.0.0, Git support G1 jouleon/jouleon#352): adds the **record file**, one
//!   record per file, for the library of a Git workspace (`library/parts/<id>.json`, file name
//!   from [`record_file_name`]): `{"format_version": 4, "kind": "mosfet" | "igbt", ...}` with
//!   the record's fields after `kind` ([`write_record`], [`read_record`]). One file per record
//!   keeps a change to one part a change to one file, so two devices that edit different parts
//!   never touch the same file. The single library file keeps its shape; migration v3 → v4:
//!   none.
//! - **5** (v4.0.0): adds the optional fields `e_on_tc` and `e_off_tc` (temperature
//!   coefficients of the switching energies in 1/K) to the `electrical` block of `parts` records.
//!   Migration v4 → v5: none, a missing coefficient is 0 (energies independent of the
//!   temperature, as before).
//! - **6** (current, v5.0.0): adds the optional block `freewheel` (freewheeling device of the E_on test, second
//!   turn-on energy, reverse conduction without charge, [`jouleon_core::losses::FreewheelData`]) to `electrical`
//!   of `parts` records and `recovery_free` to the `diode` of `igbts` records. Migration v5 → v6: none, nothing
//!   is stated (losses as before).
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
pub const FORMAT_VERSION: u32 = 6;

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

/// Oldest format version of a record file ([`read_record`]); record files exist since version 4.
const OLDEST_RECORD_VERSION: u64 = 4;

#[derive(Serialize)]
struct RecordOut<'a> {
    format_version: u32,
    #[serde(flatten)]
    record: &'a LibraryRecord,
}

/// Validates one record and writes it as a record file of version [`FORMAT_VERSION`]:
/// `format_version`, `kind` (`mosfet` or `igbt`), then the record's fields, pretty-printed in
/// declaration order (canonical: the same record always gives the same bytes, and a change of
/// one value is a one-line diff).
///
/// # Errors
///
/// Every error of [`Switch::validate`] / [`IgbtRecord::validate`].
pub fn write_record(record: &LibraryRecord) -> Result<String, LibraryError> {
    match record {
        LibraryRecord::Mosfet(s) => s.validate()?,
        LibraryRecord::Igbt(r) => r.validate()?,
    }
    let mut out = serde_json::to_string_pretty(&RecordOut {
        format_version: FORMAT_VERSION,
        record,
    })
    .map_err(|e| LibraryError::Parse(e.to_string()))?;
    out.push('\n');
    Ok(out)
}

/// Parses and validates a record file ([`write_record`]).
///
/// # Errors
///
/// [`LibraryError::Parse`] for malformed JSON, a missing or unknown `kind` or wrong types,
/// [`LibraryError::UnsupportedFormatVersion`] for a version other than 4 to
/// [`FORMAT_VERSION`], [`LibraryError::MissingSource`] (index 0) for a record without
/// `source`, and every error of the record's `validate`. Never panics.
pub fn read_record(json: &str) -> Result<LibraryRecord, LibraryError> {
    let mut root: Value =
        serde_json::from_str(json).map_err(|e| LibraryError::Parse(e.to_string()))?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| LibraryError::Parse("top level must be an object".into()))?;
    let version = obj
        .remove("format_version")
        .ok_or_else(|| LibraryError::Parse("missing field `format_version`".into()))?
        .as_u64()
        .ok_or_else(|| {
            LibraryError::Parse("`format_version` must be a non-negative integer".into())
        })?;
    if !(OLDEST_RECORD_VERSION..=u64::from(FORMAT_VERSION)).contains(&version) {
        return Err(LibraryError::UnsupportedFormatVersion {
            found: version,
            supported: FORMAT_VERSION,
        });
    }
    let id = obj.get("id").and_then(Value::as_str).map(str::to_owned);
    if matches!(obj.get("source"), None | Some(Value::Null)) {
        return Err(LibraryError::MissingSource { index: 0, id });
    }
    let record: LibraryRecord = serde_json::from_value(root).map_err(|e| {
        LibraryError::Parse(format!("record {}: {e}", id.as_deref().unwrap_or("?")))
    })?;
    match &record {
        LibraryRecord::Mosfet(s) => s.validate()?,
        LibraryRecord::Igbt(r) => r.validate()?,
    }
    Ok(record)
}

/// File name of the record file of the record `id`: `<id>.json`, with every byte outside
/// `A-Z a-z 0-9 - _ .` and a leading `.` written as `%XX` (upper-case hex), so that any id
/// gives a valid file name on Windows, Linux and Android. The reader takes the id from the
/// file content, never from the name.
pub fn record_file_name(id: &str) -> String {
    let mut name = String::with_capacity(id.len() + 5);
    for (i, b) in id.bytes().enumerate() {
        let plain = b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || (b == b'.' && i > 0);
        if plain {
            name.push(char::from(b));
        } else {
            name.push_str(&format!("%{b:02X}"));
        }
    }
    name.push_str(".json");
    name
}

/// Every record of `lib` as a record file: `(file name, content)` pairs from
/// [`record_file_name`] and [`write_record`], `parts` first, then `igbts`.
///
/// # Errors
///
/// Every error of [`validate_library`], and [`LibraryError::Parse`] when two ids give file
/// names that differ only in letter case (they would overwrite each other on Windows and
/// Android).
pub fn library_record_files(lib: &Library) -> Result<Vec<(String, String)>, LibraryError> {
    validate_library(lib)?;
    let mut seen = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(lib.parts.len() + lib.igbts.len());
    let records = lib
        .parts
        .iter()
        .cloned()
        .map(LibraryRecord::Mosfet)
        .chain(lib.igbts.iter().cloned().map(LibraryRecord::Igbt));
    for r in records {
        let name = record_file_name(r.id());
        if let Some(other) = seen.insert(name.to_lowercase(), r.id().to_string()) {
            return Err(LibraryError::Parse(format!(
                "ids `{other}` and `{}` differ only in letter case; their record files would \
                 overwrite each other",
                r.id()
            )));
        }
        out.push((name, write_record(&r)?));
    }
    Ok(out)
}

/// Reads the record files `files` (contents, in any order) into one library and validates it
/// ([`validate_library`]: unique ids across all classes). The records are sorted by id within
/// each class, so the result does not depend on the order of a directory listing.
///
/// # Errors
///
/// Every error of [`read_record`] (the message names the failing file when `files` gives a
/// name) and of [`validate_library`].
pub fn library_from_record_files<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<Library, LibraryError> {
    let mut lib = Library::default();
    for (name, json) in files {
        let rec = read_record(json).map_err(|e| match e {
            LibraryError::Parse(m) => LibraryError::Parse(format!("{name}: {m}")),
            other => other,
        })?;
        rec.add_to(&mut lib);
    }
    lib.parts.sort_by(|a, b| a.id.cmp(&b.id));
    lib.igbts.sort_by(|a, b| a.id.cmp(&b.id));
    validate_library(&lib)?;
    Ok(lib)
}
