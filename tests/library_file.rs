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

// ---------------------------------------------------------------------------------------------
// Format version 2: IGBT records (P1-LIB-02).
//
// The datasheet record `fixture-fictional-igbt-001` in `data/library_v2.json` is a fictional
// test fixture ("Fictional Test Manufacturer"), not a real part.

use jouleon_library::{
    builtin_igbts, read_library, write_library, IgbtPackage, Library, LibraryError as E,
};

const V2: &str = include_str!("data/library_v2.json");

fn v2() -> Value {
    serde_json::from_str(V2).unwrap()
}

#[test]
fn current_format_version_is_6() {
    // Version 4 added the record files (tests/record_files.rs), version 5 the temperature
    // coefficients of the switching energies, version 6 the freewheeling data.
    assert_eq!(FORMAT_VERSION, 6);
    let out: Value = serde_json::from_str(&to_json(&builtin()).unwrap()).unwrap();
    assert_eq!(out["format_version"], json!(6));
    assert_eq!(out["igbts"], json!([]));
    // Version 3 adds t_j_max; the built-in examples state one.
    assert_eq!(out["parts"][0]["t_j_max"], json!(175.0));
}

#[test]
fn stored_v2_file_migrates_to_v3_without_t_j_max() {
    let lib = read_library(V2).unwrap();
    assert!(!lib.parts.is_empty() || !lib.igbts.is_empty());
    assert!(lib.parts.iter().all(|p| p.t_j_max.is_none()));
    assert!(lib.igbts.iter().all(|r| r.t_j_max.is_none()));
    let written = write_library(&lib).unwrap();
    assert!(written.contains("\"format_version\": 6"));
    assert!(!written.contains("t_j_max"));
    assert_eq!(read_library(&written).unwrap(), lib);
}

#[test]
fn t_j_max_range_is_checked() {
    let mut parts = builtin();
    for bad in [f64::NAN, -300.0, 501.0] {
        parts[0].t_j_max = Some(bad);
        assert!(to_json(&parts).is_err(), "{bad}");
    }
    parts[0].t_j_max = Some(500.0);
    assert!(to_json(&parts).is_ok());
}

#[test]
fn stored_v1_file_migrates_to_v2() {
    let lib = read_library(V1).unwrap();
    assert_eq!(lib.parts, from_json(V1).unwrap());
    assert!(lib.igbts.is_empty());
    // Re-written in the current version and read back unchanged.
    let written = write_library(&lib).unwrap();
    assert!(written.contains("\"format_version\": 6"));
    assert_eq!(read_library(&written).unwrap(), lib);
}

#[test]
fn igbts_key_in_a_v1_file_is_an_error() {
    // Decided by the maintainer (PR #52 review, finding 3): silently dropping the records would
    // lose sourced library data when the file is saved again as v2.
    let mut v = v1();
    v["igbts"] = v2()["igbts"].clone();
    assert!(matches!(read_library(&v.to_string()), Err(E::Parse(_))));
    v["igbts"] = json!(42);
    assert!(matches!(read_library(&v.to_string()), Err(E::Parse(_))));
    // Without the key the v1 file still migrates.
    v.as_object_mut().unwrap().remove("igbts");
    assert!(read_library(&v.to_string()).unwrap().igbts.is_empty());
}

#[test]
fn stored_v2_file_loads_igbt_records() {
    let lib = read_library(V2).unwrap();
    assert_eq!(lib.parts.len(), 1);
    assert_eq!(lib.igbts.len(), 2);

    let ex = &lib.igbts[0];
    assert_eq!(ex.id, "example-fixture-igbt-650v");
    assert!(ex.is_example());
    assert_eq!(ex.package, IgbtPackage::Discrete);
    assert_eq!(ex.igbt.r_g_on, Some(10.0));
    // Values are read unchanged and mapped field by field.
    let p = ex.igbt_params().unwrap();
    assert_eq!(p.v_ce0_tc, -0.001);
    assert_eq!(p.r_ce_tc, 0.005);
    assert_eq!(p.e_scaling.k_v, 1.3);
    assert_eq!(ex.e_on_table().unwrap().energies[1], 0.00025);
    assert!(ex.e_off_table().is_err());
    assert_eq!(ex.diode_params().unwrap().e_rec_ref, 0.0003);

    let fx = &lib.igbts[1];
    assert_eq!(fx.package, IgbtPackage::Module);
    let d = fx.source.datasheet().unwrap();
    assert_eq!(d.document_number.as_deref(), Some("FTM-IGBT-0001"));
    assert_eq!(d.page, "p. 4 Fig. 1-2; p. 9 Fig. 20");
    // No switching data in the record: the mapping reports it instead of guessing.
    assert_eq!(
        fx.igbt_params(),
        Err(E::MissingValue {
            id: fx.id.clone(),
            field: "igbt.switching"
        })
    );
    assert_eq!(
        fx.diode_params(),
        Err(E::MissingValue {
            id: fx.id.clone(),
            field: "diode.recovery"
        })
    );
    // `from_json` still returns the MOSFET-like parts of a v2 file.
    assert_eq!(from_json(V2).unwrap(), lib.parts);
}

#[test]
fn v2_round_trip_is_lossless() {
    let stored = read_library(V2).unwrap();
    assert_eq!(
        read_library(&write_library(&stored).unwrap()).unwrap(),
        stored
    );

    let mut lib = Library {
        parts: builtin(),
        igbts: builtin_igbts(),
    };
    assert_eq!(read_library(&write_library(&lib).unwrap()).unwrap(), lib);

    // Values whose shortest decimal form has 17 significant digits.
    let r = &mut lib.igbts[1];
    r.igbt.on_state.v_0_tc = -(0.1 + 0.2) * 1e-3;
    r.diode.recovery.as_mut().unwrap().scaling.k_i = 1.0 / 3.0;
    r.igbt.e_on_table.as_mut().unwrap().energies[1] = std::f64::consts::PI * 1e-4;
    r.diode.z_th_jc.elements[0].tau = std::f64::consts::E * 1e-4;
    assert_eq!(read_library(&write_library(&lib).unwrap()).unwrap(), lib);
}

#[test]
fn igbt_record_without_source_is_an_error() {
    for idx in 0..2 {
        let mut v = v2();
        v["igbts"][idx].as_object_mut().unwrap().remove("source");
        let id = v["igbts"][idx]["id"].as_str().unwrap().to_owned();
        assert_eq!(
            read_library(&v.to_string()),
            Err(E::MissingSourceInList {
                list: "igbts",
                index: idx,
                id: Some(id)
            })
        );
    }
    let mut v = v2();
    v["igbts"][0]["source"] = Value::Null;
    assert!(matches!(
        read_library(&v.to_string()),
        Err(E::MissingSourceInList { index: 0, .. })
    ));
}

#[test]
fn example_igbt_claiming_datasheet_is_an_error() {
    let mut v = v2();
    v["igbts"][0]["source"] = v["igbts"][1]["source"].clone();
    assert_eq!(
        read_library(&v.to_string()),
        Err(E::ExampleClaimsDatasheet {
            id: "example-fixture-igbt-650v".into()
        })
    );
    let mut v = v2();
    v["igbts"][1]["source"] = json!({ "kind": "example" });
    assert_eq!(
        read_library(&v.to_string()),
        Err(E::ExampleNotNamedAsExample {
            id: "fixture-fictional-igbt-001".into()
        })
    );
}

#[test]
fn ids_must_be_unique_across_device_classes() {
    let mut v = v2();
    v["igbts"][0]["id"] = json!("example-fixture-si-60v");
    assert_eq!(
        read_library(&v.to_string()),
        Err(E::DuplicateId {
            id: "example-fixture-si-60v".into()
        })
    );
    let mut v = v2();
    let first = v["igbts"][1].clone();
    v["igbts"].as_array_mut().unwrap().push(first);
    assert!(matches!(
        read_library(&v.to_string()),
        Err(E::DuplicateId { .. })
    ));
}

#[test]
fn invalid_igbt_values_are_errors() {
    let cases: [(&str, Value, &str); 5] = [
        ("/igbts/0/v_ces_max", json!(-650.0), "v_ces_max"),
        (
            "/igbts/0/igbt/on_state/r_ref",
            json!(-0.02),
            "igbt.on_state",
        ),
        (
            "/igbts/0/diode/recovery/scaling/v_ref",
            json!(0.0),
            "diode.recovery",
        ),
        (
            "/igbts/0/igbt/e_on_table/currents",
            json!([0.0, 50.0, 25.0]),
            "igbt.e_on_table",
        ),
        (
            "/igbts/1/diode/z_th_jc/elements",
            json!([]),
            "diode.z_th_jc",
        ),
    ];
    for (ptr, value, field) in cases {
        let mut v = v2();
        *v.pointer_mut(ptr).unwrap() = value;
        match read_library(&v.to_string()) {
            Err(E::InvalidValue { field: f, .. }) if f == field => {}
            other => panic!("{ptr}: {other:?}"),
        }
    }
}

#[test]
fn malformed_igbt_input_returns_errors_without_panicking() {
    let inputs = [
        r#"{"format_version": 2, "parts": [], "igbts": {}}"#,
        r#"{"format_version": 2, "parts": [], "igbts": [42]}"#,
        r#"{"format_version": 2, "parts": [], "igbts": [{}]}"#,
        r#"{"format_version": 2, "parts": [], "igbts": [{"id": "x", "source": {"kind": "example"}}]}"#,
        r#"{"format_version": 2, "igbts": []}"#,
        r#"{"format_version": 0, "parts": []}"#,
    ];
    for input in inputs {
        assert!(read_library(input).is_err(), "accepted: {input:?}");
    }
    // Wrong package kind and wrong type of a nested number.
    let mut v = v2();
    v["igbts"][0]["package"] = json!("press_pack");
    assert!(matches!(read_library(&v.to_string()), Err(E::Parse(_))));
    let mut v = v2();
    v["igbts"][0]["igbt"]["on_state"]["v_0_ref"] = json!("0.7 V");
    assert!(matches!(read_library(&v.to_string()), Err(E::Parse(_))));
    // `igbts` is optional in v2.
    assert_eq!(
        read_library(r#"{"format_version": 2, "parts": []}"#).unwrap(),
        Library::default()
    );
    for end in (0..V2.len()).filter(|&i| V2.is_char_boundary(i)) {
        let _ = read_library(&V2[..end]);
    }
}

#[test]
fn write_library_refuses_invalid_igbt_records() {
    let mut lib = Library {
        parts: vec![],
        igbts: builtin_igbts(),
    };
    lib.igbts[0].i_c_nom = 0.0;
    assert!(matches!(
        write_library(&lib),
        Err(E::InvalidValue {
            field: "i_c_nom",
            ..
        })
    ));
}

#[test]
fn record_lookup_and_is_empty_cover_both_device_classes() {
    use jouleon_library::datasheet::LibraryRecord;
    let empty = jouleon_library::Library::default();
    assert!(empty.is_empty());
    assert_eq!(empty.record("example-si-100v"), None);

    let lib = jouleon_library::Library {
        parts: vec![jouleon_library::find("example-si-100v").unwrap()],
        igbts: vec![jouleon_library::find_igbt("example-igbt-1200v").unwrap()],
    };
    assert!(!lib.is_empty());
    assert!(matches!(
        lib.record("example-si-100v"),
        Some(LibraryRecord::Mosfet(s)) if s == lib.parts[0]
    ));
    assert!(matches!(
        lib.record("example-igbt-1200v"),
        Some(LibraryRecord::Igbt(r)) if r == lib.igbts[0]
    ));
    assert_eq!(lib.record("example-gan-650v"), None);
}
