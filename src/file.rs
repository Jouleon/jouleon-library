//! Library file format (JSON) for importing and exporting records.
//!
//! ```json
//! { "format_version": 1, "parts": [ { "id": "...", ..., "source": { "kind": "example" } } ] }
//! ```
//!
//! Reading is strict: `format_version` must be supported, every part must have a `source`, and
//! all records must pass [`crate::validate_all`]. Unknown extra fields are ignored (forward
//! compatibility). Writing validates first, so an invalid record is never written.
//!
//! Any change to the serialised shape bumps [`FORMAT_VERSION`] and adds a migration plus a test
//! that reads a stored file of the previous version (`tests/data/`).

use crate::{validate_all, LibraryError, Switch};
use serde::Serialize;
use serde_json::Value;

/// Current library file format version. Files with another version are rejected.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Serialize)]
struct FileOut<'a> {
    format_version: u32,
    parts: &'a [Switch],
}

/// Parses and validates a library file.
///
/// Errors: [`LibraryError::Parse`] for malformed JSON or wrong types,
/// [`LibraryError::UnsupportedFormatVersion`], [`LibraryError::MissingSource`] for a part
/// without `source` (or `source: null`), and every error of [`crate::validate_all`].
pub fn from_json(json: &str) -> Result<Vec<Switch>, LibraryError> {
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
    if version != u64::from(FORMAT_VERSION) {
        return Err(LibraryError::UnsupportedFormatVersion {
            found: version,
            supported: FORMAT_VERSION,
        });
    }

    let parts = obj
        .get("parts")
        .ok_or_else(|| LibraryError::Parse("missing field `parts`".into()))?
        .as_array()
        .ok_or_else(|| LibraryError::Parse("`parts` must be an array".into()))?;

    let mut out = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let id = part.get("id").and_then(Value::as_str).map(str::to_owned);
        if matches!(part.get("source"), None | Some(Value::Null)) {
            return Err(LibraryError::MissingSource { index, id });
        }
        let switch: Switch = serde_json::from_value(part.clone()).map_err(|e| {
            let name = id.as_deref().unwrap_or("?");
            LibraryError::Parse(format!("part {index} ({name}): {e}"))
        })?;
        out.push(switch);
    }
    validate_all(&out)?;
    Ok(out)
}

/// Validates the records and writes them as a library file of version [`FORMAT_VERSION`].
pub fn to_json(parts: &[Switch]) -> Result<String, LibraryError> {
    validate_all(parts)?;
    serde_json::to_string_pretty(&FileOut {
        format_version: FORMAT_VERSION,
        parts,
    })
    .map_err(|e| LibraryError::Parse(e.to_string()))
}
