//! Mapping of IGBT library records to the `jouleon-core` loss parameters.
//!
//! Expected values are evaluated by hand from the record values and the model equations in
//! `jouleon_core::losses::igbt` (Graovac/Pürschel 2009, section 2; Wintrich et al. 2015,
//! section 3.3), or taken from the independent oracle of the reference case
//! `tests/reference/topology/b6-spwm-igbt` (`oracle.py`). None is obtained by running the code
//! under test.

use jouleon_core::losses::{EnergyScaling, IgbtParams};
use jouleon_library::{find_igbt, read_library, IgbtRecord};
use serde_json::Value;

const B6_CASE: &str = include_str!("../../../tests/reference/topology/b6-spwm-igbt/case.json");

fn rel_close(actual: f64, expected: f64, rel: f64) -> bool {
    (actual - expected).abs() <= rel * expected.abs()
}

#[track_caller]
fn assert_rel(actual: f64, expected: f64, rel: f64) {
    assert!(
        rel_close(actual, expected, rel),
        "actual {actual}, expected {expected}, rel tol {rel}"
    );
}

fn r100a() -> IgbtRecord {
    find_igbt("example-igbt-1200v-100a").unwrap()
}

#[test]
fn igbt_params_map_field_by_field() {
    // Written out by hand from the record in `builtin_igbts()`.
    let expected = IgbtParams {
        t_j_ref: 25.0,
        v_ce0_ref: 0.8,
        v_ce0_tc: -1e-3,
        r_ce_ref: 0.010,
        r_ce_tc: 0.004,
        e_on_ref: 2e-3,
        e_off_ref: 3e-3,
        e_scaling: EnergyScaling {
            i_ref: 100.0,
            v_ref: 600.0,
            t_j_ref: 125.0,
            k_i: 1.0,
            k_v: 1.4,
            tc_e: 0.003,
        },
    };
    assert_eq!(r100a().igbt_params().unwrap(), expected);
}

/// Temperature convention: V_CE0 absolute in V/K, r_CE relative in 1/K.
///
/// At T_j = 150 °C (ΔT = 125 K from 25 °C):
/// V_CE0 = 0.8 V − 1e-3 V/K · 125 K = 0.675 V;
/// r_CE = 0.010 Ω · (1 + 0.004/K · 125 K) = 0.015 Ω;
/// v_CE(100 A) = 0.675 V + 0.015 Ω · 100 A = 2.175 V.
#[test]
fn igbt_on_state_follows_temperature_convention() {
    let p = r100a().igbt_params().unwrap();
    assert_rel(p.v_ce0(150.0).unwrap(), 0.675, 1e-12);
    assert_rel(p.r_ce(150.0).unwrap(), 0.015, 1e-12);
    assert_rel(p.v_ce(100.0, 150.0).unwrap(), 2.175, 1e-12);
}

/// At T_j = 150 °C: V_F0 = 1.0 V − 2e-3 V/K · 125 K = 0.75 V;
/// r_F = 0.008 Ω · (1 + 0.002/K · 125 K) = 0.010 Ω; v_F(100 A) = 1.75 V.
#[test]
fn diode_on_state_follows_temperature_convention() {
    let p = r100a().diode_params().unwrap();
    assert_eq!(p.v_f0_ref, 1.0);
    assert_eq!(p.v_f0_tc, -2e-3);
    assert_eq!(p.r_f_ref, 0.008);
    assert_eq!(p.r_f_tc, 0.002);
    assert_eq!(p.e_rec_ref, 1e-3);
    assert_eq!(p.e_scaling.k_i, 0.6);
    assert_rel(p.v_f0(150.0).unwrap(), 0.75, 1e-12);
    assert_rel(p.r_f(150.0).unwrap(), 0.010, 1e-12);
    assert_rel(p.v_f(100.0, 150.0).unwrap(), 1.75, 1e-12);
}

/// The record above has V_F0,ref = 1.0 V, where an absolute and a relative coefficient give the
/// same number. The diode of `example-fixture-igbt-650v` in `data/library_v2.json` has
/// V_F0,ref = 0.9 V, TC = −2e-3 at 25 °C. At 150 °C (ΔT = 125 K):
/// absolute (V/K): 0.9 V − 2e-3 V/K · 125 K = 0.65 V; relative (1/K) would give
/// 0.9 V · (1 − 0.25) = 0.675 V. r_F = 0.015 Ω · (1 + 0.002/K · 125 K) = 0.01875 Ω.
#[test]
fn diode_threshold_coefficient_is_absolute() {
    let lib = read_library(include_str!("data/library_v2.json")).unwrap();
    let r = lib
        .igbts
        .iter()
        .find(|r| r.id == "example-fixture-igbt-650v")
        .unwrap();
    let p = r.diode_params().unwrap();
    assert_eq!(p.v_f0_ref, 0.9);
    assert_eq!(p.v_f0_tc, -0.002);
    assert_rel(p.v_f0(150.0).unwrap(), 0.65, 1e-12);
    assert!(!rel_close(p.v_f0(150.0).unwrap(), 0.675, 1e-3));
    assert_rel(p.r_f(150.0).unwrap(), 0.01875, 1e-12);
}

/// E = E_ref · (I/I_ref)^K_i · (V/V_ref)^K_v · (1 + TC_E·(T_j − T_ref)).
///
/// - E_on(50 A, 600 V, 125 °C) = 2 mJ · 0.5 = 1 mJ.
/// - E_off(100 A, 600 V, 25 °C) = 3 mJ · (1 − 0.3) = 2.1 mJ.
/// - E_on(100 A, 300 V, 125 °C) = 2 mJ · 0.5^1.4 = 0.75785828326 mJ.
/// - E_rec(100 A, 300 V, 125 °C) = 1 mJ · 0.5^0.6 = 0.65975395539 mJ.
/// - E_rec(50 A, 600 V, 25 °C) = 1 mJ · 0.5^0.6 · (1 − 0.6) = 0.26390158215 mJ.
///
/// The fractional powers are given to 11 significant digits (0.5^1.4 = 0.378929141627,
/// 0.5^0.6 = 0.659753955386), so rel 1e-9 holds.
#[test]
fn switching_energies_scale_from_the_test_point() {
    let r = r100a();
    let t = r.igbt_params().unwrap();
    let d = r.diode_params().unwrap();
    assert_rel(t.e_on(50.0, 600.0, 125.0).unwrap(), 1.0e-3, 1e-12);
    assert_rel(t.e_off(100.0, 600.0, 25.0).unwrap(), 2.1e-3, 1e-12);
    assert_rel(t.e_on(100.0, 300.0, 125.0).unwrap(), 0.75785828326e-3, 1e-9);
    assert_rel(
        d.e_rec(100.0, 300.0, 125.0).unwrap(),
        0.65975395539e-3,
        1e-9,
    );
    assert_rel(d.e_rec(50.0, 600.0, 25.0).unwrap(), 0.26390158215e-3, 1e-9);
}

/// The E_on/E_off tables of `example-igbt-1200v-100a` follow the same scaling law at their grid
/// points. Between grid points (75 A, 75 °C) the trilinear value equals the law because the law
/// is linear in I and T_j for K_i = 1:
/// E_on = 2 mJ · 0.75 · (1 − 0.15) = 1.275 mJ, E_off = 3 mJ · 0.75 · 0.85 = 1.9125 mJ.
#[test]
fn energy_tables_map_and_agree_with_the_scaled_point() {
    let r = r100a();
    let on = r.e_on_table().unwrap();
    let off = r.e_off_table().unwrap();
    for (table, e) in [(on, 1.275e-3), (off, 1.9125e-3)] {
        let v = table.energy(75.0, 600.0, 75.0).unwrap();
        assert_rel(v.value, e, 1e-12);
        assert!(!v.extrapolated.any());
    }
    // Grid point (150 A, 600 V, 25 °C): E_on = 2 mJ · 1.5 · 0.7 = 2.1 mJ (stored exactly).
    assert_eq!(on.energy(150.0, 600.0, 25.0).unwrap().value, 2.1e-3);
    assert!(r.e_rec_table().is_err());
}

/// `example-igbt-1200v` carries the inline device data of the B6 reference case.
#[test]
fn b6_example_matches_reference_case_device() {
    let case: Value = serde_json::from_str(B6_CASE).unwrap();
    let input = &case["input"];
    let dev = &input["device"];
    let num = |v: &Value| v.as_f64().unwrap();
    let t_j = num(&input["t_j"]);

    let r = find_igbt(dev["id"].as_str().unwrap()).unwrap();
    let t = r.igbt_params().unwrap();
    let d = r.diode_params().unwrap();

    assert_eq!(t.v_ce0(t_j).unwrap(), num(&dev["u_ce0"]));
    assert_eq!(t.r_ce(t_j).unwrap(), num(&dev["r_ce"]));
    assert_eq!(d.v_f0(t_j).unwrap(), num(&dev["u_f0"]));
    assert_eq!(d.r_f(t_j).unwrap(), num(&dev["r_f"]));
    assert_eq!(t.e_on_ref, num(&dev["e_on_ref"]));
    assert_eq!(t.e_off_ref, num(&dev["e_off_ref"]));
    assert_eq!(d.e_rec_ref, num(&dev["e_rec_ref"]));
    for s in [&t.e_scaling, &d.e_scaling] {
        // The case assumes linear scaling without temperature dependence.
        assert_eq!(s, &EnergyScaling::linear(150.0, 600.0, 125.0));
        assert_eq!(s.i_ref, num(&dev["i_ref"]));
        assert_eq!(s.v_ref, num(&dev["v_ref"]));
    }

    // Switching losses with the mean switched current Î/π of a sine half-wave (K_i = 1), against
    // the oracle values of the case (`expected`, computed by `oracle.py`).
    let expected = |path: &str| {
        case["expected"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["path"] == path)
            .map(|e| num(&e["value"]))
            .unwrap()
    };
    let i_sw = num(&input["i_peak"]) / std::f64::consts::PI;
    let v_dc = num(&input["v_dc"]);
    let f_sw = num(&input["f_sw"]);
    assert_rel(
        t.switching_loss(i_sw, v_dc, f_sw, t_j).unwrap(),
        expected("/igbt/switching_w"),
        1e-9,
    );
    assert_rel(
        d.recovery_loss(i_sw, v_dc, f_sw, t_j).unwrap(),
        expected("/diode/reverse_recovery_w"),
        1e-9,
    );
}
