//! Real parts of the built-in library against their datasheets. `figures_agree_with_the_tables` is
//! an independent check (figures against tables); the thermal chains and the switching energies are
//! checks of the fit.

use jouleon_core::circuit::detailed::{DoublePulse, Freewheel, GateDrive};
use jouleon_library::{builtin, builtin_detailed_mosfets, find, find_detailed_mosfet, ExtractedBy};

fn close(got: f64, want: f64, tol: f64, what: &str) {
    assert!((got / want - 1.0).abs() <= tol, "{what}: {got} for {want}");
}

/// Every real part is in both lists, valid and with the same ratings.
#[test]
fn loss_and_edge_records_belong_together() {
    let real: Vec<_> = builtin().into_iter().filter(|s| !s.is_example()).collect();
    assert_eq!(real.len(), 2);
    for s in &real {
        s.validate().unwrap();
        // A person has compared the values with the datasheet.
        match &s.source.datasheet().unwrap().extracted_by {
            ExtractedBy::AiImport { reviewer } => assert!(!reviewer.contains("pending")),
            ExtractedBy::Manual { by } => assert!(!by.is_empty()),
        }
        let d = find_detailed_mosfet(&s.id).unwrap();
        d.validate().unwrap();
        assert_eq!(s.v_ds_max, d.v_ds_max);
        assert_eq!(s.electrical.r_ds_on_25, d.r_ds_on_25);
        assert_eq!(s.electrical.r_ds_on_tc, d.r_ds_on_tc);
    }
    let edges = builtin_detailed_mosfets();
    assert_eq!(edges.iter().filter(|d| !d.source.is_example()).count(), 2);
}

/// The Foster chains against points of the curve they were fitted to, and R_th,jc of the table.
#[test]
fn thermal_impedance_of_the_figures() {
    // G3R40MT12K Fig. 13, G3F25MT06K Fig. 14. 5 %: 3 % for reading the figure, 3 % for the fit.
    for (id, r_th, points) in [
        (
            "G3R40MT12K",
            0.53,
            [(1e-4, 0.046), (1e-3, 0.172), (1e-2, 0.281)],
        ),
        (
            "G3F25MT06K",
            0.51,
            [(1e-4, 0.0345), (1e-3, 0.186), (1e-2, 0.410)],
        ),
    ] {
        let z = find(id).unwrap().z_th_jc;
        close(z.r_th(), r_th, 1e-9, id);
        for (t, want) in points {
            close(z.z_th(t), want, 0.05, id);
        }
    }
}

/// E_oss, Q_oss and g_fs of the tables on p. 2; the records use the capacitance and transfer
/// figures. 5 % for reading the capacitances; 10 % for the slope of a square law through two
/// points.
#[test]
fn figures_agree_with_the_tables() {
    for (id, v, e_oss, q_oss, g_fs) in [
        ("G3R40MT12K", 800.0, 34e-6, 128e-9, 16.1),
        ("G3F25MT06K", 400.0, 19e-6, 134e-9, 19.2),
    ] {
        let m = find_detailed_mosfet(id).unwrap().model().unwrap();
        close(m.e_oss(v).unwrap(), e_oss, 0.05, id);
        close(m.q_oss(v).unwrap(), q_oss, 0.05, id);
        // Slope at V_DS = 10 V, I_D = 35 A.
        let i = |v_gs| m.channel_current(v_gs, 10.0, 25.0).unwrap();
        let (mut lo, mut hi) = (5.0, 15.0);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if i(mid) < 35.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        close((i(lo + 0.05) - i(lo - 0.05)) / 0.1, g_fs, 0.10, id);
    }
}

/// E_on + E_off of the tables on p. 2 from a double pulse at the same conditions.
///
/// The datasheets do not give the stray inductance; 31 nH with both packages is an assumption
/// (5 to 30 nH in the loop change the sum by ±7 %, hence 10 %). The sum has the heat of the ringing
/// in it, the G3R40MT12K has one value fitted to E_off.
/// Only the sum is compared: the measured E_off has the energy of C_oss in it, the model counts
/// it at turn-on. For larger gate resistances the G3F25MT06K is up to 50 % too low.
#[test]
fn switching_energy_at_the_datasheet_point() {
    for (id, v_bus, v_on, r_g, want) in [
        ("G3R40MT12K", 800.0, 15.0, 4.0, 238e-6 + 70e-6),
        ("G3F25MT06K", 400.0, 18.0, 2.2, 46e-6 + 23e-6),
    ] {
        let d = find_detailed_mosfet(id).unwrap();
        let dut = d.model().unwrap();
        let drive = GateDrive {
            v_on,
            v_off: -5.0,
            r_g_on: r_g,
            r_g_off: r_g,
            t_edge: 5e-9,
        };
        let r = DoublePulse {
            v_bus,
            i_load: 35.0,
            t_j: 25.0,
            dut: dut.clone(),
            package: d.package,
            drive,
            freewheel: Freewheel::Mosfet {
                model: Box::new(dut),
                package: d.package,
                drive,
            },
            l_loop: 15e-9,
            r_loop: 0.05,
            c_load: 0.0,
            t_window: 600e-9,
            rel_tol: 1e-4,
        }
        .run_to_end()
        .unwrap();
        close(r.loss(), want, 0.10, id);
    }
}

/// The switching energies over the temperature against the figures (read off at 300 dpi), relative to
/// 25 °C: the straight line stays within 4 %. The freewheeling diode of both figures is the body diode of the same
/// part, so the rise of E_on holds the rise of its recovery charge.
#[test]
fn switching_energies_over_the_temperature() {
    for (id, on_25, on, off_25, off) in [
        (
            "G3R40MT12K", // Fig. 25
            233.0,
            [251.9, 270.5, 291.9, 315.1, 338.1, 364.0],
            70.5,
            [70.5; 6],
        ),
        (
            "G3F25MT06K", // Fig. 27
            52.4,
            [53.2, 54.5, 56.3, 58.6, 61.5, 65.0],
            34.6,
            [35.3, 35.9, 36.6, 37.3, 37.9, 38.7],
        ),
    ] {
        let e = find(id).unwrap().electrical;
        for (k, t) in [50.0, 75.0, 100.0, 125.0, 150.0, 175.0]
            .into_iter()
            .enumerate()
        {
            let (e_on, e_off) = e.switching_energies(t).unwrap();
            close(e_on / e.e_on_ref, on[k] / on_25, 0.04, id);
            close(e_off / e.e_off_ref, off[k] / off_25, 0.04, id);
        }
    }
}
