//! Record files of the library, since format 4 (Git support G1, jouleon/jouleon#352): one record per file,
//! canonical bytes, file names from ids, strict reading.
//!
//! `data/record_v4_*.json` to `data/record_v6_*.json` are the first MOSFET and the first IGBT record of `data/library_v2.json` (fictional test
//! fixtures, not real parts) as stored record files.

use jouleon_core::losses::{FreewheelData, FreewheelKind, TurnOnEnergy};
use jouleon_library::datasheet::LibraryRecord;
use jouleon_library::{
    library_from_record_files, library_record_files, read_library, read_record, record_file_name,
    write_record, LibraryError, FORMAT_VERSION,
};
use serde_json::{json, Value};

const V2: &str = include_str!("data/library_v2.json");
const MOSFET: &str = include_str!("data/record_v6_mosfet.json");
const IGBT: &str = include_str!("data/record_v6_igbt.json");
const MOSFET_V5: &str = include_str!("data/record_v5_mosfet.json");
const IGBT_V5: &str = include_str!("data/record_v5_igbt.json");
const MOSFET_V4: &str = include_str!("data/record_v4_mosfet.json");
const IGBT_V4: &str = include_str!("data/record_v4_igbt.json");

#[test]
fn stored_record_files_hold_the_records_of_the_v2_file() {
    let lib = read_library(V2).unwrap();
    assert_eq!(
        read_record(MOSFET).unwrap(),
        LibraryRecord::Mosfet(lib.parts[0].clone())
    );
    assert_eq!(
        read_record(IGBT).unwrap(),
        LibraryRecord::Igbt(lib.igbts[0].clone())
    );
}

/// Version 4 has no temperature coefficient of the switching energies (0), version 5 no statement about the
/// freewheeling device; nothing else changes.
#[test]
fn stored_older_record_files_migrate() {
    for (old, new) in [
        (MOSFET_V4, MOSFET),
        (IGBT_V4, IGBT),
        (MOSFET_V5, MOSFET),
        (IGBT_V5, IGBT),
    ] {
        let rec = read_record(old).unwrap();
        assert_eq!(rec, read_record(new).unwrap());
        assert_eq!(write_record(&rec).unwrap(), new);
        if let LibraryRecord::Mosfet(s) = rec {
            assert_eq!((s.electrical.e_on_tc, s.electrical.e_off_tc), (0.0, 0.0));
            assert!(s.electrical.freewheel.is_empty());
        }
    }
}

/// A coefficient that is set is written and read back.
#[test]
fn temperature_coefficients_round_trip() {
    let mut rec = read_record(MOSFET).unwrap();
    if let LibraryRecord::Mosfet(s) = &mut rec {
        s.electrical.e_on_tc = 0.0036;
    }
    let json = write_record(&rec).unwrap();
    assert!(json.contains("\"e_on_tc\": 0.0036") && !json.contains("e_off_tc"));
    assert_eq!(read_record(&json).unwrap(), rec);
}

/// What a part states about freewheeling is written with the names of the format and read back.
#[test]
fn freewheel_data_round_trip() {
    let mut rec = read_record(MOSFET).unwrap();
    if let LibraryRecord::Mosfet(s) = &mut rec {
        s.electrical.freewheel = FreewheelData {
            e_on_diode: Some(FreewheelKind::WithRecovery),
            e_on_other: Some(TurnOnEnergy {
                e_ref: 2e-5,
                tc: 0.001,
            }),
            recovery_free: false,
        };
    }
    let v: Value = serde_json::from_str(&write_record(&rec).unwrap()).unwrap();
    assert_eq!(
        v["electrical"]["freewheel"],
        json!({"e_on_diode": "with_recovery", "e_on_other": {"e_ref": 2e-5, "tc": 0.001}})
    );
    assert_eq!(read_record(&v.to_string()).unwrap(), rec);
    if let LibraryRecord::Mosfet(s) = &mut rec {
        s.electrical.freewheel.e_on_diode = None;
    }
    assert!(matches!(
        write_record(&rec),
        Err(LibraryError::InvalidValue { field, .. }) if field == "electrical.freewheel"
    ));

    let mut rec = read_record(IGBT).unwrap();
    if let LibraryRecord::Igbt(r) = &mut rec {
        r.diode.recovery = None;
        r.diode.e_rec_table = None;
        r.diode.recovery_free = true;
    }
    let json = write_record(&rec).unwrap();
    assert!(json.contains("\"recovery_free\": true"));
    assert_eq!(read_record(&json).unwrap(), rec);
}

#[test]
fn writing_a_read_record_gives_identical_bytes() {
    for stored in [MOSFET, IGBT] {
        let rec = read_record(stored).unwrap();
        assert_eq!(write_record(&rec).unwrap(), stored);
    }
}

#[test]
fn record_file_starts_with_version_and_kind() {
    let v: Value = serde_json::from_str(MOSFET).unwrap();
    assert_eq!(v["format_version"], 6);
    assert_eq!(FORMAT_VERSION, 6);
    let lines: Vec<&str> = MOSFET.lines().take(3).collect();
    assert_eq!(
        lines,
        ["{", "  \"format_version\": 6,", "  \"kind\": \"mosfet\","]
    );
}

#[test]
fn changing_one_value_changes_one_line() {
    let mut rec = read_record(MOSFET).unwrap();
    if let LibraryRecord::Mosfet(s) = &mut rec {
        s.electrical.r_ds_on_25 = 0.004;
    }
    let new = write_record(&rec).unwrap();
    let changed: Vec<(&str, &str)> = MOSFET
        .lines()
        .zip(new.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(MOSFET.lines().count(), new.lines().count());
    assert_eq!(
        changed,
        [("    \"r_ds_on_25\": 0.003,", "    \"r_ds_on_25\": 0.004,")]
    );
}

#[test]
fn library_splits_into_record_files_and_back() {
    let lib = read_library(V2).unwrap();
    let files = library_record_files(&lib).unwrap();
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "example-fixture-si-60v.json",
            "example-fixture-igbt-650v.json",
            "fixture-fictional-igbt-001.json"
        ]
    );
    assert_eq!(files[0].1, MOSFET);
    // Any order of the files gives the same library.
    let back = library_from_record_files(files.iter().rev().map(|(n, j)| (n.as_str(), j.as_str())))
        .unwrap();
    assert_eq!(back, lib);
}

#[test]
fn duplicate_ids_across_files_are_rejected() {
    let r = library_from_record_files([("a.json", MOSFET), ("b.json", MOSFET)]);
    assert!(matches!(r, Err(LibraryError::DuplicateId { .. })), "{r:?}");
}

#[test]
fn file_names_are_safe_for_any_id() {
    assert_eq!(record_file_name("IMZA65R048M1H"), "IMZA65R048M1H.json");
    assert_eq!(record_file_name("a/b c"), "a%2Fb%20c.json");
    assert_eq!(record_file_name(".hidden"), "%2Ehidden.json");
    assert_eq!(record_file_name("x.y_z-1"), "x.y_z-1.json");
    assert_eq!(record_file_name("Ω"), "%CE%A9.json");
    assert_eq!(record_file_name("con"), "con.json"); // "con.json" is a valid Windows name
}

#[test]
fn ids_that_differ_only_in_case_are_refused_for_record_files() {
    let mut lib = read_library(V2).unwrap();
    let mut upper = lib.parts[0].clone();
    upper.id = upper.id.to_uppercase().replace("EXAMPLE-", "example-");
    lib.parts.push(upper);
    let r = library_record_files(&lib);
    assert!(
        matches!(&r, Err(LibraryError::Parse(m)) if m.contains("letter case")),
        "{r:?}"
    );
}

#[test]
fn bad_record_files_are_errors_not_panics() {
    let no_source = MOSFET.replace("\"source\"", "\"origin\"");
    assert!(matches!(
        read_record(&no_source),
        Err(LibraryError::MissingSource { index: 0, .. })
    ));
    let v3 = MOSFET.replace("\"format_version\": 6", "\"format_version\": 3");
    assert!(matches!(
        read_record(&v3),
        Err(LibraryError::UnsupportedFormatVersion { found: 3, .. })
    ));
    let v9 = MOSFET.replace("\"format_version\": 6", "\"format_version\": 9");
    assert!(read_record(&v9).unwrap_err().to_string().contains('9'));
    let kind = MOSFET.replace("\"kind\": \"mosfet\"", "\"kind\": \"triac\"");
    assert!(matches!(read_record(&kind), Err(LibraryError::Parse(_))));
    for bad in ["", "[]", "{", "{\"format_version\": \"4\"}", "null"] {
        assert!(read_record(bad).is_err(), "{bad}");
    }
}
