//! End-to-end tests of the import: fixture → candidate → confirmation → library file.
//!
//! FIXTURE ONLY: every number here belongs to the fictional `example-mosfet-650v` datasheet
//! (`fixture.rs`) or the fictional IGBT page below. The expected values are read off the
//! fixture text by hand (independent of the extractor), converted with the SI prefixes.

use super::*;
use crate::{read_library, write_library, ExtractedBy, Library, Source};
use jouleon_core::losses::{FreewheelData, FreewheelKind, TurnOnEnergy};

/// Page texts of the MOSFET fixture: from the PDF when the `pdf` feature is on.
fn mosfet_pages() -> Vec<String> {
    #[cfg(feature = "pdf")]
    {
        extract_pages(&fixture::example_mosfet_650v_pdf()).unwrap()
    }
    #[cfg(not(feature = "pdf"))]
    {
        // Same text as pdf-extract returns for the generated fixture.
        vec![
            "example-mosfet-650v 650 V N-channel power MOSFET\nFIXTURE: fictional\nManufacturer: Example Semiconductors (fictional)\nDocument number: EX-DS-0001 Revision 1.2 2026-11-30\nDrain-source voltage VDS 650 V\nContinuous drain current ID TC = 25 °C 30 A\nPulsed drain current ID,pulse tp = 10 µs 90 A\nThermal resistance, junction - case Rth(j-c) – 0.45 0.55 K/W\n".into(),
            "Drain-source on-state resistance RDS(on) VGS = 10 V, ID = 15 A, Tj = 25 °C – 45 60 mΩ\nVGS = 10 V, ID = 15 A, Tj = 150 °C – 98 – mΩ\nTotal gate charge Qg VDS = 400 V, ID = 15 A, VGS = 0 to 10 V – 68 – nC\nDiode forward voltage VSD VGS = 0 V, IF = 15 A, Tj = 25 °C – 0.9 1.2 V\nReverse recovery charge Qrr VR = 400 V, IF = 15 A, diF/dt = 100 A/µs – 450 – nC\n".into(),
            "Turn-on energy Eon VDS = 400 V, ID = 15 A, RG = 10 Ω, Tj = 25 °C – 120 – µJ\nTurn-off energy Eoff VDS = 400 V, ID = 15 A, RG = 10 Ω, Tj = 25 °C – 35 – µJ\nTotal switching energy Ets VDS = 400 V, ID = 15 A, RG = 10 Ω, Tj = 25 °C – 155 – µJ\n".into(),
        ]
    }
}

fn assert_field(c: &DatasheetCandidate, key: FieldKey, value_si: f64, page: u32) {
    let f = c
        .field(key)
        .unwrap_or_else(|| panic!("{key} not found in {:#?}", c.fields));
    assert!(
        (f.value_si - value_si).abs() <= 1e-12 * value_si.abs(),
        "{key}: {} != {value_si}",
        f.value_si
    );
    assert_eq!(f.page, Some(page), "{key}");
    assert_eq!(f.status, FieldStatus::Unconfirmed, "{key}");
    assert_eq!(f.origin, Origin::Heuristic, "{key}");
    assert!(!f.quote.is_empty(), "{key}");
}

#[test]
fn heuristic_finds_every_key_of_the_fixture() {
    let c = extract_candidate(&mosfet_pages());
    assert_eq!(c.device_kind, DeviceKind::Mosfet);
    assert_eq!(c.part_number, "example-mosfet-650v");
    assert_eq!(c.manufacturer, "Example Semiconductors (fictional)");
    assert_eq!(c.document_number.as_deref(), Some("EX-DS-0001"));
    assert_eq!(c.revision, "Revision 1.2");
    assert!(c.document_title.starts_with("example-mosfet-650v"));

    // Fixture values (fictional) → SI.
    assert_field(&c, FieldKey::VDsMax, 650.0, 1);
    assert_field(&c, FieldKey::IDNom, 30.0, 1); // not the pulsed 90 A
    assert_field(&c, FieldKey::RThJc, 0.45, 1); // typ column
    assert_field(&c, FieldKey::RDsOn25, 45e-3, 2);
    assert_field(&c, FieldKey::RDsOnHot, 98e-3, 2);
    assert_field(&c, FieldKey::QG, 68e-9, 2);
    assert_field(&c, FieldKey::VF, 0.9, 2);
    assert_field(&c, FieldKey::QRr, 450e-9, 2);
    assert_field(&c, FieldKey::EOn, 120e-6, 3);
    assert_field(&c, FieldKey::EOff, 35e-6, 3);
    assert_field(&c, FieldKey::ETs, 155e-6, 3);
    assert_field(&c, FieldKey::ETestCurrent, 15.0, 3);
    assert_field(&c, FieldKey::ETestVoltage, 400.0, 3);
    assert_field(&c, FieldKey::ETestTJ, 25.0, 3);
    assert_field(&c, FieldKey::ETestRG, 10.0, 3);

    let r = c.field(FieldKey::RDsOn25).unwrap();
    assert_eq!(r.statistic, Statistic::Typ);
    assert_eq!(r.unit_in_document, "mΩ");
    let syms: Vec<_> = r.conditions.iter().map(|c| c.symbol.as_str()).collect();
    assert_eq!(syms, ["VGS", "ID", "Tj"]);
    assert!(r.quote.contains("45 60"));
    let hot = c.field(FieldKey::RDsOnHot).unwrap();
    assert_eq!(hot.conditions[2].value_si, 150.0);
    assert_eq!(c.field(FieldKey::RThJc).unwrap().statistic, Statistic::Typ);
    assert_eq!(
        c.field(FieldKey::VDsMax).unwrap().statistic,
        Statistic::Rating
    );
    let qrr = c.field(FieldKey::QRr).unwrap();
    assert_eq!(qrr.conditions[2].symbol, "diF/dt");
    assert!((qrr.conditions[2].value_si - 100e6).abs() < 1e-3);

    // Not in a datasheet table: left for the user, never guessed.
    for k in [FieldKey::RDsOnTc, FieldKey::TauThJc] {
        assert!(c.field(k).is_none(), "{k}");
    }
    // Nothing that is not in the fixture.
    let keys: Vec<FieldKey> = c.fields.iter().map(|f| f.key).collect();
    assert_eq!(keys.len(), 15, "{keys:?}");
}

fn confirm_input() -> ConfirmInput {
    ConfirmInput {
        // A datasheet record must not use an `example-*` id; the fictional fixture is imported
        // under a fixture id (as in the provenance tests of `igbt.rs`).
        id: "fixture-fictional-mosfet-650v".into(),
        description: "Fictional 650 V MOSFET imported from the test fixture".into(),
        technology: "Si MOSFET".into(),
        package: None,
        freewheel: FreewheelData {
            e_on_diode: Some(FreewheelKind::WithRecovery),
            e_on_other: Some(TurnOnEnergy {
                e_ref: 70e-6,
                tc: 0.0,
            }),
            recovery_free: false,
        },
        reviewer: "test reviewer".into(),
        url: None,
    }
}

#[test]
fn confirm_refuses_unconfirmed_and_missing_values() {
    let c = extract_candidate(&mosfet_pages());
    let Err(DatasheetError::Incomplete {
        missing,
        unconfirmed,
    }) = confirm(&c, &confirm_input())
    else {
        panic!("must refuse")
    };
    assert_eq!(missing, [FieldKey::RDsOnTc, FieldKey::TauThJc]);
    assert_eq!(
        unconfirmed,
        [
            FieldKey::VDsMax,
            FieldKey::RDsOn25,
            FieldKey::EOn,
            FieldKey::EOff,
            FieldKey::ETestCurrent,
            FieldKey::ETestVoltage,
            FieldKey::RThJc,
        ]
    );
    // Information-only values (Q_g, E_ts, …) are not part of the list.
    let checklist = c.checklist();
    let required: Vec<FieldKey> = checklist
        .iter()
        .filter(|i| i.required)
        .map(|i| i.key)
        .collect();
    assert_eq!(required.len(), 9);
    assert!(checklist.iter().any(|i| i.key == FieldKey::RDsOnTc
        && i.needs_user_input
        && i.state == ChecklistState::Missing));

    // Confirming everything except one value still fails, naming that value.
    let mut c2 = c.clone();
    for k in FieldKey::all() {
        c2.confirm_field(k);
    }
    c2.fields
        .iter_mut()
        .find(|f| f.key == FieldKey::EOff)
        .unwrap()
        .status = FieldStatus::Unconfirmed;
    c2.set_user_value(
        FieldKey::RDsOnTc,
        0.0078,
        "1/K",
        "from the fixture's 150 °C row",
    )
    .unwrap();
    c2.set_user_value(FieldKey::TauThJc, 2e-3, "s", "fixture value")
        .unwrap();
    assert_eq!(
        confirm(&c2, &confirm_input()),
        Err(DatasheetError::Incomplete {
            missing: vec![],
            unconfirmed: vec![FieldKey::EOff]
        })
    );
}

/// The user's review in the dialog: confirm every proposed value, type the two values the
/// table does not give, correct one value.
fn reviewed() -> DatasheetCandidate {
    let mut c = extract_candidate(&mosfet_pages());
    for k in FieldKey::all() {
        c.confirm_field(k);
    }
    c.set_user_value(FieldKey::RDsOnTc, 0.0078, "1/K", "fictional fixture value")
        .unwrap();
    c.set_user_value(FieldKey::TauThJc, 2e-3, "s", "fictional fixture value")
        .unwrap();
    c
}

#[test]
fn confirmed_record_round_trips_through_the_library_file() {
    let c = reviewed();
    let record = confirm(&c, &confirm_input()).unwrap();
    let LibraryRecord::Mosfet(s) = &record else {
        panic!("expected a MOSFET record")
    };
    assert_eq!(s.v_ds_max, 650.0);
    assert_eq!(s.electrical.r_ds_on_25, 45e-3);
    assert_eq!(s.electrical.r_ds_on_tc, 0.0078);
    assert_eq!(s.electrical.e_on_ref, 120e-6);
    assert_eq!(s.electrical.e_off_ref, 35e-6);
    assert_eq!(s.electrical.i_ref, 15.0);
    assert_eq!(s.electrical.v_ref, 400.0);
    assert_eq!(s.electrical.freewheel, confirm_input().freewheel);
    assert_eq!(s.z_th_jc.elements.len(), 1);
    assert_eq!(s.z_th_jc.elements[0].r, 0.45);
    assert_eq!(s.z_th_jc.elements[0].tau, 2e-3);
    let Source::Datasheet(d) = &s.source else {
        panic!("datasheet source expected")
    };
    assert_eq!(d.manufacturer, "Example Semiconductors (fictional)");
    assert_eq!(d.revision, "Revision 1.2");
    assert_eq!(d.document_number.as_deref(), Some("EX-DS-0001"));
    assert_eq!(
        d.page,
        "p. 1: V_DS, R_th(j-c); p. 2: R_DS(on) (25 °C); p. 3: E_on, E_off, I (E test), \
         V (E test); user input: α(R_DS(on)), τ_th(j-c), freewheeling diode of E_on, E_on (other diode)"
    );
    assert_eq!(
        d.extracted_by,
        ExtractedBy::AiImport {
            reviewer: "test reviewer".into()
        }
    );

    let mut lib = Library::default();
    record.clone().add_to(&mut lib);
    let json = write_library(&lib).unwrap();
    let back = read_library(&json).unwrap();
    assert_eq!(back, lib);
    // The record as JSON (what the app receives) round-trips too.
    let j = serde_json::to_string(&record).unwrap();
    assert_eq!(serde_json::from_str::<LibraryRecord>(&j).unwrap(), record);
}

#[test]
fn confirm_checks_consistency_and_provenance() {
    // Example ids cannot cite a datasheet.
    let mut input = confirm_input();
    input.id = "example-mosfet-650v".into();
    assert!(matches!(
        confirm(&reviewed(), &input),
        Err(DatasheetError::Library(
            crate::LibraryError::ExampleClaimsDatasheet { .. }
        ))
    ));
    let mut input = confirm_input();
    input.reviewer = " ".into();
    assert!(matches!(
        confirm(&reviewed(), &input),
        Err(DatasheetError::Inconsistent(_))
    ));
    // R_DS(on) "at 25 °C" that was measured at 150 °C.
    let mut c = reviewed();
    let hot = c.field(FieldKey::RDsOnHot).unwrap().clone();
    let r = c
        .fields
        .iter_mut()
        .find(|f| f.key == FieldKey::RDsOn25)
        .unwrap();
    r.conditions = hot.conditions;
    assert!(matches!(
        confirm(&c, &confirm_input()),
        Err(DatasheetError::Inconsistent(_))
    ));
    // A value from the document without its page.
    let mut c = reviewed();
    c.fields[0].page = None;
    assert!(matches!(
        confirm(&c, &confirm_input()),
        Err(DatasheetError::MissingProvenance { .. })
    ));
    // Blank metadata is caught by the library validation.
    let mut c = reviewed();
    c.manufacturer = String::new();
    assert!(matches!(
        confirm(&c, &confirm_input()),
        Err(DatasheetError::Library(
            crate::LibraryError::EmptyField { .. }
        ))
    ));
    // Duplicate keys.
    let mut c = reviewed();
    let dup = c.fields[0].clone();
    c.fields.push(dup);
    assert!(matches!(
        confirm(&c, &confirm_input()),
        Err(DatasheetError::DuplicateKey { .. })
    ));
}

#[test]
fn candidate_json_round_trips() {
    let c = extract_candidate(&mosfet_pages());
    let j = serde_json::to_value(&c).unwrap();
    assert_eq!(j["device_kind"], "mosfet");
    assert_eq!(j["fields"][0]["status"], "unconfirmed");
    assert_eq!(j["fields"][0]["origin"], "heuristic");
    let back: DatasheetCandidate = serde_json::from_value(j).unwrap();
    assert_eq!(back, c);
}

#[test]
fn excerpt_of_the_fixture_keeps_every_value_line() {
    let e = relevant_excerpt(&mosfet_pages(), 4_000);
    for needle in [
        "--- page 1 ---",
        "--- page 2 ---",
        "--- page 3 ---",
        "VDS 650 V",
        "– 45 60 mΩ",
        "Tj = 150 °C",
        "– 120 – µJ",
        "0.45 0.55 K/W",
    ] {
        assert!(e.contains(needle), "{needle} missing in {e}");
    }
    assert!(!e.contains("Static characteristics"));
    assert!(!e.contains("Maximum ratings"));
}

/// Fictional IGBT datasheet page (FIXTURE ONLY, made-up values), as text.
fn igbt_pages() -> Vec<String> {
    vec![
        "example-igbt-1200v-fixture 1200 V IGBT with diode (fictional)\n\
         Manufacturer: Example Semiconductors (fictional)\n\
         Rev. 0.1\n\
         Collector-emitter voltage VCES 1200 V\n\
         Collector current, nominal IC,nom 100 A\n\
         Repetitive peak collector current ICRM 200 A\n\
         Collector-emitter saturation voltage VCE(sat) IC = 100 A, Tvj = 25 °C – 1.7 2.1 V\n\
         Turn-on energy Eon VCE = 600 V, IC = 100 A, RG = 4.7 Ω, Tvj = 25 °C – 9.5 – mJ\n\
         VCE = 600 V, IC = 100 A, RG = 4.7 Ω, Tvj = 150 °C – 14 – mJ\n\
         Turn-off energy Eoff VCE = 600 V, IC = 100 A, RG = 4.7 Ω, Tvj = 150 °C – 7.5 – mJ\n\
         Reverse recovery energy Erec VR = 600 V, IF = 100 A, Tvj = 150 °C – 5 – mJ\n\
         Thermal resistance, junction to case, IGBT RthJC – – 0.25 K/W\n\
         Thermal resistance, junction to case, diode RthJCD – – 0.4 K/W\n"
            .into(),
    ]
}

#[test]
fn heuristic_reads_igbt_tables() {
    let c = extract_candidate(&igbt_pages());
    assert_eq!(c.device_kind, DeviceKind::Igbt);
    assert_eq!(c.revision, "Rev. 0.1");
    assert_field(&c, FieldKey::VCesMax, 1200.0, 1);
    assert_field(&c, FieldKey::ICNom, 100.0, 1);
    assert_field(&c, FieldKey::VCeSat, 1.7, 1);
    // IGBT: energies at the highest T_j (continuation row), E_off and E_rec at 150 °C.
    assert_field(&c, FieldKey::EOn, 14e-3, 1);
    assert_field(&c, FieldKey::EOff, 7.5e-3, 1);
    assert_field(&c, FieldKey::ERec, 5e-3, 1);
    assert_field(&c, FieldKey::ETestTJ, 150.0, 1);
    assert_field(&c, FieldKey::ETestCurrent, 100.0, 1);
    assert_field(&c, FieldKey::ETestVoltage, 600.0, 1);
    assert_field(&c, FieldKey::ETestRG, 4.7, 1);
    assert_field(&c, FieldKey::RThJc, 0.25, 1);
    assert_field(&c, FieldKey::RThJcDiode, 0.4, 1);
    assert_eq!(c.field(FieldKey::RThJc).unwrap().statistic, Statistic::Max);
    assert!(c.field(FieldKey::EOn).unwrap().note.is_some()); // two rows found
}

#[test]
fn igbt_record_needs_the_user_fits_and_builds_once_given() {
    let mut c = extract_candidate(&igbt_pages());
    for k in FieldKey::all() {
        c.confirm_field(k);
    }
    let mut input = confirm_input();
    input.id = "fixture-fictional-igbt-1200v".into();
    input.technology = "Si IGBT".into();
    input.package = Some(crate::IgbtPackage::Module);
    let Err(DatasheetError::Incomplete { missing, .. }) = confirm(&c, &input) else {
        panic!("must refuse")
    };
    assert!(missing.contains(&FieldKey::IgbtVCe0));
    assert!(missing.contains(&FieldKey::IgbtEKV));
    assert!(missing.contains(&FieldKey::DiodeEKI));
    assert!(missing.contains(&FieldKey::TauThJcDiode));
    // Fictional fit values typed by the user.
    for (k, v) in [
        (FieldKey::IgbtOnTJRef, 25.0),
        (FieldKey::IgbtVCe0, 0.8),
        (FieldKey::IgbtVCe0Tc, -1e-3),
        (FieldKey::IgbtRCe, 9e-3),
        (FieldKey::IgbtRCeTc, 4e-3),
        (FieldKey::DiodeOnTJRef, 25.0),
        (FieldKey::DiodeVF0, 0.9),
        (FieldKey::DiodeVF0Tc, -1.5e-3),
        (FieldKey::DiodeRF, 6e-3),
        (FieldKey::DiodeRFTc, 3e-3),
        (FieldKey::IgbtEKI, 1.0),
        (FieldKey::IgbtEKV, 1.35),
        (FieldKey::IgbtETc, 3e-3),
        (FieldKey::DiodeEKI, 0.6),
        (FieldKey::DiodeEKV, 0.6),
        (FieldKey::DiodeETc, 6e-3),
        (FieldKey::TauThJc, 0.05),
        (FieldKey::TauThJcDiode, 0.04),
    ] {
        c.set_user_value(k, v, k.spec().dimension.si_unit(), "fixture")
            .unwrap();
    }
    let record = confirm(&c, &input).unwrap();
    let LibraryRecord::Igbt(r) = &record else {
        panic!("expected an IGBT record")
    };
    let sw = r.igbt.switching.as_ref().unwrap();
    assert_eq!((sw.e_on_ref, sw.e_off_ref), (14e-3, 7.5e-3));
    assert_eq!(sw.scaling.t_j_ref, 150.0);
    assert_eq!(sw.scaling.k_v, 1.35);
    assert_eq!(r.diode.recovery.as_ref().unwrap().e_rec_ref, 5e-3);
    assert_eq!(r.igbt.r_g_on, Some(4.7));
    assert_eq!(r.diode.z_th_jc.elements[0].r, 0.4);
    let mut lib = Library::default();
    record.add_to(&mut lib);
    assert_eq!(read_library(&write_library(&lib).unwrap()).unwrap(), lib);

    // An antiparallel SiC Schottky diode has no E_rec; a record cannot state both.
    input.freewheel.recovery_free = true;
    assert!(confirm(&c, &input).is_err());
    c.fields.retain(|f| f.key != FieldKey::ERec);
    let LibraryRecord::Igbt(r) = confirm(&c, &input).unwrap() else {
        panic!("expected an IGBT record")
    };
    assert_eq!(
        r.diode_params().unwrap().freewheel_kind(),
        Some(FreewheelKind::WithoutRecovery)
    );
    let Source::Datasheet(d) = &r.source else {
        panic!("datasheet source expected")
    };
    assert!(d.page.ends_with("no reverse recovery") && !d.page.contains("other diode"));
}

#[test]
fn extractor_never_panics_on_odd_text() {
    let odd = [
        "",
        "=",
        "= = =",
        "VGS =",
        "Tj = °C",
        "RDS(on) – – – mΩ",
        "Eon 1e400 µJ",
        "µ°Ω–—−",
        "RDS(on) VGS = 10 to",
        "x = 1 to 2",
        "Ω = 3 Ω",
    ];
    let pages: Vec<String> = odd.iter().map(|s| (*s).to_owned()).collect();
    let c = extract_candidate(&pages);
    assert!(c.fields.is_empty(), "{:?}", c.fields);
    let _ = relevant_excerpt(&pages, 50);
}

#[test]
fn heuristic_notes_cross_check_findings_and_checklist_warns() {
    // FIXTURE ONLY: a turn-on energy printed with a lost µ (25 J at 400 V / 15 A).
    let pages = vec!["Turn-on energy Eon VDS = 400 V, ID = 15 A, Tj = 25 °C – 25 – J\n".to_owned()];
    let c = extract_candidate(&pages);
    let e = c.field(FieldKey::EOn).unwrap();
    assert_eq!(e.value_si, 25.0);
    assert!(
        e.note.as_deref().unwrap().contains("E/(V·I)"),
        "{:?}",
        e.note
    );
    assert_eq!(c.notes.len(), 1);
    let item = c
        .checklist()
        .into_iter()
        .find(|i| i.key == FieldKey::EOn)
        .unwrap();
    assert_eq!(item.warnings.len(), 1);

    // R_DS(on) from the max column: the checklist says the record expects typ.
    let mut c = reviewed();
    assert!(c
        .checklist()
        .iter()
        .all(|i| i.key != FieldKey::RDsOn25 || i.warnings.is_empty()));
    c.fields
        .iter_mut()
        .find(|f| f.key == FieldKey::RDsOn25)
        .unwrap()
        .statistic = Statistic::Max;
    let w = c
        .checklist()
        .into_iter()
        .find(|i| i.key == FieldKey::RDsOn25)
        .unwrap()
        .warnings;
    assert!(w[0].contains("typical"), "{w:?}");
}
