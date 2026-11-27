//! Library file loading: provenance rules, strict reading, lossless round trip.
//!
//! The datasheet record in `data/library_v1.json` is a fictional test fixture
//! (`fixture-fictional-001`, "Fictional Test Manufacturer"), not a real part.

use jouleon_library::{
    builtin, from_json, to_json, ExtractedBy, LibraryError, Source, FORMAT_VERSION,
};
use serde_json::{json, Value};

const V1: &str = include_str!("data/library_v1.json");

fn v1() -> Value {
    serde_json::from_str(V1).unwrap()
}

fn load(v: &Value) -> Result<Vec<jouleon_library::Switch>, LibraryError> {
    from_json(&v.to_string())
}

#[test]
fn stored_v1_file_loads_with_provenance() {
    let parts = from_json(V1).unwrap();
    assert_eq!(parts.len(), 2);

    assert_eq!(parts[0].id, "example-fixture-si-60v");
    assert!(parts[0].is_example());

    let d = parts[1].source.datasheet().unwrap();
    assert_eq!(d.title, "Fictional test datasheet");
    assert_eq!(d.manufacturer, "Fictional Test Manufacturer");
    assert_eq!(d.document_number.as_deref(), Some("FTM-0001"));
    assert_eq!(d.revision, "Rev. 1.0");
    assert_eq!(d.page, "p. 3 Tab. 2; p. 7 Fig. 9");
    assert_eq!(
        d.extracted_by,
        ExtractedBy::AiImport {
            reviewer: "test-reviewer".into()
        }
    );
    // Values are read unchanged from the file.
    assert_eq!(parts[1].electrical.r_ds_on_25, 0.03);
    assert_eq!(parts[1].z_th_jc.elements[1].tau, 0.01);
}

#[test]
fn record_without_source_is_an_error() {
    for idx in 0..2 {
        let mut v = v1();
        v["parts"][idx].as_object_mut().unwrap().remove("source");
        let id = v["parts"][idx]["id"].as_str().unwrap().to_owned();
        assert_eq!(
            load(&v),
            Err(LibraryError::MissingSource {
                index: idx,
                id: Some(id)
            })
        );
    }
    let mut v = v1();
    v["parts"][1]["source"] = Value::Null;
    assert!(matches!(
        load(&v),
        Err(LibraryError::MissingSource { index: 1, .. })
    ));
}

#[test]
fn record_without_source_is_rejected_by_plain_deserialize_too() {
    let mut part = v1()["parts"][0].clone();
    part.as_object_mut().unwrap().remove("source");
    let r: Result<jouleon_library::Switch, _> = serde_json::from_value(part);
    assert!(r.unwrap_err().to_string().contains("source"));
}

#[test]
fn example_part_claiming_datasheet_is_an_error() {
    let mut v = v1();
    v["parts"][0]["source"] = v["parts"][1]["source"].clone();
    assert_eq!(
        load(&v),
        Err(LibraryError::ExampleClaimsDatasheet {
            id: "example-fixture-si-60v".into()
        })
    );
}

#[test]
fn non_example_part_marked_as_example_is_an_error() {
    let mut v = v1();
    v["parts"][1]["source"] = json!({ "kind": "example" });
    assert_eq!(
        load(&v),
        Err(LibraryError::ExampleNotNamedAsExample {
            id: "fixture-fictional-001".into()
        })
    );
}

#[test]
fn incomplete_datasheet_reference_is_an_error() {
    for field in ["title", "manufacturer", "revision", "page", "extracted_by"] {
        let mut v = v1();
        v["parts"][1]["source"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            matches!(load(&v), Err(LibraryError::Parse(ref m)) if m.contains(field)),
            "{field}: {:?}",
            load(&v)
        );
    }
    let mut v = v1();
    v["parts"][1]["source"]["revision"] = json!("");
    assert_eq!(
        load(&v),
        Err(LibraryError::EmptyField {
            id: "fixture-fictional-001".into(),
            field: "source.revision"
        })
    );
    let mut v = v1();
    v["parts"][1]["source"]["extracted_by"] = json!({ "method": "ai_import" });
    assert!(matches!(load(&v), Err(LibraryError::Parse(ref m)) if m.contains("reviewer")));
}

#[test]
fn unknown_source_kind_is_an_error() {
    let mut v = v1();
    v["parts"][1]["source"]["kind"] = json!("trust_me");
    assert!(matches!(load(&v), Err(LibraryError::Parse(_))));
}

#[test]
fn format_version_is_checked() {
    let mut v = v1();
    v["format_version"] = json!(FORMAT_VERSION + 1);
    assert_eq!(
        load(&v),
        Err(LibraryError::UnsupportedFormatVersion {
            found: u64::from(FORMAT_VERSION) + 1,
            supported: FORMAT_VERSION
        })
    );
    let mut v = v1();
    v.as_object_mut().unwrap().remove("format_version");
    assert!(matches!(load(&v), Err(LibraryError::Parse(_))));
    let mut v = v1();
    v["format_version"] = json!(-1);
    assert!(matches!(load(&v), Err(LibraryError::Parse(_))));
}

#[test]
fn duplicate_ids_are_an_error() {
    let mut v = v1();
    let first = v["parts"][0].clone();
    v["parts"].as_array_mut().unwrap().push(first);
    assert_eq!(
        load(&v),
        Err(LibraryError::DuplicateId {
            id: "example-fixture-si-60v".into()
        })
    );
}

#[test]
fn malformed_input_returns_errors_without_panicking() {
    let inputs = [
        "",
        "   ",
        "null",
        "[]",
        "42",
        "{",
        r#"{"format_version": 1}"#,
        r#"{"format_version": 1, "parts": {}}"#,
        r#"{"format_version": 1, "parts": [42]}"#,
        r#"{"format_version": 1, "parts": [{}]}"#,
        r#"{"format_version": 1, "parts": [{"id": 5, "source": {"kind": "example"}}]}"#,
        r#"{"format_version": "1", "parts": []}"#,
        r#"{"format_version": 1.5, "parts": []}"#,
    ];
    for input in inputs {
        assert!(from_json(input).is_err(), "accepted: {input:?}");
    }
    // Every prefix of a valid file is either valid or an error, never a panic.
    for end in (0..V1.len()).filter(|&i| V1.is_char_boundary(i)) {
        let _ = from_json(&V1[..end]);
    }
}

#[test]
fn empty_library_is_valid() {
    assert_eq!(
        from_json(r#"{"format_version": 1, "parts": []}"#).unwrap(),
        vec![]
    );
}

#[test]
fn round_trip_is_lossless() {
    let builtin = builtin();
    assert_eq!(from_json(&to_json(&builtin).unwrap()).unwrap(), builtin);

    let stored = from_json(V1).unwrap();
    assert_eq!(from_json(&to_json(&stored).unwrap()).unwrap(), stored);

    // Values whose shortest decimal form has 17 significant digits.
    let mut parts = builtin;
    parts[0].electrical.r_ds_on_25 = 0.1 + 0.2;
    parts[0].electrical.e_on_ref = 1.0 / 3.0 * 1e-4;
    parts[0].z_th_jc.elements[0].tau = std::f64::consts::PI * 1e-5;
    assert_eq!(from_json(&to_json(&parts).unwrap()).unwrap(), parts);
}

#[test]
fn to_json_refuses_invalid_records() {
    let mut parts = builtin();
    parts[0].source = from_json(V1).unwrap()[1].source.clone();
    assert!(matches!(
        to_json(&parts),
        Err(LibraryError::ExampleClaimsDatasheet { .. })
    ));
    parts[0].source = Source::Example {
        note: String::new(),
    };
    to_json(&parts).unwrap();
}
