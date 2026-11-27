//! # jouleon-library
//!
//! Component library. Phase 0 ships a few **generic example parts with illustrative values**
//! (not taken from any real datasheet) so that the CLI, MCP server and app have something to
//! calculate with. Phase 1 replaces this with a SQLite database and datasheet import.
//!
//! Every record carries a [`Source`]: either a datasheet reference (title, manufacturer,
//! revision, page, who extracted it) or the explicit [`Source::Example`] marker. Parts named
//! `example-*` must use the example marker and must not claim a datasheet. Records are checked
//! with [`Switch::validate`] / [`validate_all`]; loading data with a missing source is an error.

mod error;
pub mod file;
pub mod provenance;

pub use error::LibraryError;
pub use file::{from_json, to_json, FORMAT_VERSION};
pub use provenance::{is_example_id, DatasheetRef, ExtractedBy, Source, EXAMPLE_ID_PREFIX};

use jouleon_core::losses::MosfetParams;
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
    ///   AI import names its reviewer.
    pub fn validate(&self) -> Result<(), LibraryError> {
        let id = &self.id;
        let empty = |field: &'static str| LibraryError::EmptyField {
            id: id.clone(),
            field,
        };
        if is_blank(id) {
            return Err(empty("id"));
        }
        if is_blank(&self.description) {
            return Err(empty("description"));
        }
        match (&self.source, is_example_id(id)) {
            (Source::Datasheet(_), true) => {
                return Err(LibraryError::ExampleClaimsDatasheet { id: id.clone() })
            }
            (Source::Example { .. }, false) => {
                return Err(LibraryError::ExampleNotNamedAsExample { id: id.clone() })
            }
            (Source::Example { .. }, true) => {
                if !self.description.to_lowercase().contains("example") {
                    return Err(LibraryError::ExampleDescriptionMissingMarker { id: id.clone() });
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

/// The built-in example library.
pub fn builtin() -> Vec<Switch> {
    vec![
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
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.15, tau: 2e-4 },
                    FosterElement { r: 0.35, tau: 5e-3 },
                ],
            },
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
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.10, tau: 5e-4 },
                    FosterElement { r: 0.25, tau: 1e-2 },
                ],
            },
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
            },
            z_th_jc: Foster {
                elements: vec![
                    FosterElement { r: 0.20, tau: 1e-4 },
                    FosterElement { r: 0.40, tau: 3e-3 },
                ],
            },
            source: builtin_example_source(),
        },
    ]
}

/// Finds a part in the built-in library by id.
pub fn find(id: &str) -> Option<Switch> {
    builtin().into_iter().find(|s| s.id == id)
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
    fn builtin_parts_are_flagged_examples_and_valid() {
        let lib = builtin();
        validate_all(&lib).unwrap();
        for s in &lib {
            assert!(is_example_id(&s.id), "{}", s.id);
            assert!(s.is_example(), "{}", s.id);
            assert!(s.source.datasheet().is_none(), "{}", s.id);
        }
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
