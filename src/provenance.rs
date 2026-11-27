//! Provenance of library records: where the values of a part come from.
//!
//! Every [`crate::Switch`] carries a [`Source`]. There are exactly two kinds:
//!
//! - [`Source::Datasheet`]: the values were taken from a manufacturer datasheet. The record names
//!   the document (title, manufacturer, optional document number), its revision and the
//!   page/figure/table the values come from, plus who extracted them ([`ExtractedBy`]).
//! - [`Source::Example`]: a generic example part with illustrative values that do **not** come
//!   from any real datasheet. Such parts must have an id starting with [`EXAMPLE_ID_PREFIX`].
//!
//! The rules are checked by [`crate::Switch::validate`]; see `docs/agents/implementation/library-io.md`.

use serde::{Deserialize, Serialize};

/// Id prefix that marks a generic example part (compared ASCII case-insensitively).
pub const EXAMPLE_ID_PREFIX: &str = "example-";

/// Returns `true` if `id` names a generic example part, i.e. starts with [`EXAMPLE_ID_PREFIX`]
/// (ASCII case-insensitive, so `Example-…` cannot slip past the rule).
pub fn is_example_id(id: &str) -> bool {
    id.len() >= EXAMPLE_ID_PREFIX.len()
        && id.as_bytes()[..EXAMPLE_ID_PREFIX.len()]
            .eq_ignore_ascii_case(EXAMPLE_ID_PREFIX.as_bytes())
}

/// Where the values of a library record come from. Required on every record.
///
/// Serialised internally tagged with `"kind": "datasheet" | "example"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// Values taken from a manufacturer datasheet.
    Datasheet(DatasheetRef),
    /// Generic example part with illustrative values, not taken from any datasheet.
    Example {
        /// Free-text note on how the illustrative values were chosen (may be empty).
        #[serde(default)]
        note: String,
    },
}

impl Source {
    /// Returns `true` for [`Source::Example`].
    pub fn is_example(&self) -> bool {
        matches!(self, Source::Example { .. })
    }

    /// Returns the datasheet reference, or `None` for an example part.
    pub fn datasheet(&self) -> Option<&DatasheetRef> {
        match self {
            Source::Datasheet(d) => Some(d),
            Source::Example { .. } => None,
        }
    }
}

/// Reference to the datasheet the values of a record were taken from.
///
/// All text fields except `document_number` and `url` are required and must not be blank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasheetRef {
    /// Datasheet title as printed on the document, e.g. the part number and family.
    pub title: String,
    /// Manufacturer name.
    pub manufacturer: String,
    /// Manufacturer document number, if the datasheet has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_number: Option<String>,
    /// Datasheet revision or version string exactly as printed (e.g. "Rev. 2.1", "2023-04-12").
    pub revision: String,
    /// Page(s), figure(s) or table(s) the values come from, e.g. "p. 3 Tab. 2; p. 7 Fig. 9".
    pub page: String,
    /// Where the document was obtained, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Who extracted the values from the datasheet.
    pub extracted_by: ExtractedBy,
}

/// Who extracted the values of a datasheet record.
///
/// Serialised internally tagged with `"method": "manual" | "ai_import"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum ExtractedBy {
    /// Typed in by a person from the datasheet.
    Manual {
        /// Name or handle of the person (may be empty if unknown).
        #[serde(default)]
        by: String,
    },
    /// Extracted by an AI import and checked by a human reviewer.
    AiImport {
        /// Name or handle of the human reviewer. Required and must not be blank.
        reviewer: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_prefix_is_case_insensitive() {
        assert!(is_example_id("example-si-100v"));
        assert!(is_example_id("Example-si-100v"));
        assert!(is_example_id("EXAMPLE-x"));
        assert!(!is_example_id("examples-x"));
        assert!(!is_example_id("my-example-x"));
        assert!(!is_example_id("exam"));
        assert!(!is_example_id(""));
        // Multi-byte input must not panic.
        assert!(!is_example_id("éxample-x"));
    }

    #[test]
    fn source_kind_helpers() {
        let e = Source::Example {
            note: String::new(),
        };
        assert!(e.is_example());
        assert!(e.datasheet().is_none());
        let d = Source::Datasheet(DatasheetRef {
            title: "t".into(),
            manufacturer: "m".into(),
            document_number: None,
            revision: "r".into(),
            page: "p".into(),
            url: None,
            extracted_by: ExtractedBy::Manual { by: String::new() },
        });
        assert!(!d.is_example());
        assert_eq!(d.datasheet().unwrap().title, "t");
    }
}
