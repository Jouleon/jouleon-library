//! Built-in records of real parts. Every value comes from the datasheet named in the source, or
//! is marked in a comment as fitted or assumed.

use crate::detailed::{BodyDiode, DetailedMosfet, TransferPoint};
use crate::provenance::{DatasheetRef, ExtractedBy, Source};
use crate::{measured_with, Switch};
use jouleon_core::circuit::detailed::{CapacitancePoint, Package};
use jouleon_core::losses::{FreewheelKind, MosfetParams};
use jouleon_core::thermal::{Foster, FosterElement};

/// Person who compared the values with the datasheets.
const REVIEWER: &str = "Lukas";

/// Source of a Navitas GeneSiC part; `title` as printed on the datasheet.
fn navitas(part: &str, title: &str, revision: &str, page: &str) -> Source {
    Source::Datasheet(DatasheetRef {
        title: format!("{part} {title}"),
        manufacturer: "Navitas Semiconductor (GeneSiC)".into(),
        document_number: None,
        revision: revision.into(),
        page: page.into(),
        url: Some(format!(
            "https://assets.navitassemi.com/{part}_datasheet.pdf"
        )),
        extracted_by: ExtractedBy::AiImport {
            reviewer: REVIEWER.into(),
        },
    })
}

fn foster(elements: &[(f64, f64)]) -> Foster {
    Foster {
        elements: elements
            .iter()
            .map(|&(r, tau)| FosterElement { r, tau })
            .collect(),
    }
}

/// Loss records: conduction, switching energies at one operating point, thermal chain.
///
/// `r_ds_on_tc` is the straight line between the table values at 25 and 175 °C; the curves of the
/// datasheets are bent, at 100 °C the line is up to 9 % too high. The switching energies are measured with
/// the body diode of the same part as freewheeling diode, so E_on contains its recovery; their temperature
/// coefficients are straight lines through the figures, within 4 %. R_th,jc and the thermal chains
/// are the maximum values of the datasheets.
pub(crate) fn switches() -> Vec<Switch> {
    vec![
        Switch {
            id: "G3R40MT12K".into(),
            description: "GeneSiC 1200 V, 40 mΩ (15 V) SiC MOSFET, TO-247-4; switching energies \
                          with R_G = 4 Ω, V_GS = −5/+15 V at 25 °C"
                .into(),
            technology: "SiC MOSFET".into(),
            v_ds_max: 1200.0,
            electrical: MosfetParams {
                r_ds_on_25: 40e-3,
                // 57 mΩ at 175 °C.
                r_ds_on_tc: (57.0 / 40.0 - 1.0) / 150.0,
                e_on_ref: 238e-6,
                e_off_ref: 70e-6,
                i_ref: 35.0,
                v_ref: 800.0,
                // Fig. 25: E_on 233, 271, 315 and 364 µJ at 25, 75, 125 and 175 °C; E_off constant.
                e_on_tc: 3.6e-3,
                e_off_tc: 0.0,
                freewheel: measured_with(FreewheelKind::WithRecovery),
            },
            // Fit of the single-pulse curve of Fig. 13, within 4 % from 10 µs on.
            z_th_jc: foster(&[(0.016, 1.6e-5), (0.185, 6.2e-4), (0.329, 3.7e-2)]),
            t_j_max: Some(175.0),
            source: navitas(
                "G3R40MT12K",
                "1200V 34mΩ SiC MOSFET",
                "Rev 23/Aug",
                "p. 1 ratings; p. 2 electrical characteristics; p. 3 R_th,jc; p. 7 Fig. 13; p. 10 Fig. 25",
            ),
        },
        Switch {
            id: "G3F25MT06K".into(),
            description: "GeneSiC 650 V, 20.5 mΩ (18 V) SiC MOSFET, TO-247-4; switching energies \
                          with R_G = 2.2 Ω, V_GS = −5/+18 V at 25 °C"
                .into(),
            technology: "SiC MOSFET".into(),
            v_ds_max: 650.0,
            electrical: MosfetParams {
                r_ds_on_25: 20.5e-3,
                // 27 mΩ at 175 °C.
                r_ds_on_tc: (27.0 / 20.5 - 1.0) / 150.0,
                // Table and Fig. 24. Fig. 25 and 27 show about 52 and 35 µJ for the same point.
                e_on_ref: 46e-6,
                e_off_ref: 23e-6,
                i_ref: 35.0,
                v_ref: 400.0,
                // Fig. 27: E_on 52, 54.5, 58.6 and 65 µJ, E_off 34.6, 35.9, 37.3 and 38.7 µJ at 25, 75, 125 and
                // 175 °C.
                e_on_tc: 1.4e-3,
                e_off_tc: 0.8e-3,
                freewheel: measured_with(FreewheelKind::WithRecovery),
            },
            // Fit of the single-pulse curve of Fig. 14, within 2 % from 10 µs on.
            z_th_jc: foster(&[(0.1, 3.7e-4), (0.205, 2.1e-3), (0.205, 1.4e-2)]),
            t_j_max: Some(175.0),
            source: navitas(
                "G3F25MT06K",
                "650 V 20.5 mΩ SiC MOSFET",
                "Rev 24/Aug",
                "p. 1 ratings; p. 2 electrical characteristics; p. 3 R_th,jc; p. 7 Fig. 14; p. 10 Fig. 27",
            ),
        },
    ]
}

/// Rows (V_DS in V; C_iss, C_oss, C_rss in pF) read off a capacitance figure.
fn capacitances(rows: &[(f64, f64, f64, f64)]) -> Vec<CapacitancePoint> {
    rows.iter()
        .map(|&(v_ds, c_iss, c_oss, c_rss)| CapacitancePoint {
            v_ds,
            c_iss: c_iss / 1e12,
            c_oss: c_oss / 1e12,
            c_rss: c_rss / 1e12,
        })
        .collect()
}

/// Not in the datasheets: typical stray inductances of a TO-247-4 package.
fn to_247_4() -> Package {
    Package {
        l_d: 4e-9,
        l_s: 4e-9,
        l_g: 5e-9,
        kelvin_source: true,
    }
}

/// Records for real switching edges.
///
/// No reverse recovery: Q_rr at 25 °C (120 and 165 nC) is mostly the charge of the output
/// capacitance (Q_oss = 128 and 134 nC), which the model has already. At 175 °C Q_rr is 300 and
/// 320 nC, and one record holds one recovery only: there the switching loss comes out about 40 %
/// too low (Fig. 25 and Fig. 27), which the descriptions say.
///
/// The capacitances up to 10 V are estimates: the voltage axis of the figures does not resolve
/// them. Together with the other rows they give the Q_oss and E_oss of the tables (`tests/parts.rs`).
pub(crate) fn detailed() -> Vec<DetailedMosfet> {
    vec![
        DetailedMosfet {
            id: "G3R40MT12K".into(),
            description: "GeneSiC 1200 V, 40 mΩ (15 V) SiC MOSFET, TO-247-4. For 25 °C: without \
                          reverse recovery, switching loss at 175 °C about 40 % too low"
                .into(),
            v_ds_max: 1200.0,
            // Fig. 4, 25 °C.
            transfer: [
                TransferPoint {
                    v_gs: 7.31,
                    i_d: 17.0,
                },
                TransferPoint {
                    v_gs: 10.08,
                    i_d: 63.0,
                },
            ],
            alpha: 2.0,
            // Fig. 4: the 175 °C curve gives 5.40 V at 17 A and 7.88 V at 63 A.
            v_th_tc: -0.0106,
            mobility_exp: -0.55,
            lambda: 0.0,
            // Fitted to E_off in Fig. 22, the datasheet does not give it.
            dibl: 1.8e-3,
            v_gs_on: 15.0,
            r_ds_on_25: 40e-3,
            r_ds_on_tc: (57.0 / 40.0 - 1.0) / 150.0,
            // Fig. 11, up to 10 V estimated; the row at 800 V from the table.
            capacitances: capacitances(&[
                (0.0, 4000.0, 2700.0, 1000.0),
                (1.0, 3700.0, 2200.0, 500.0),
                (2.0, 3500.0, 1800.0, 300.0),
                (3.0, 3300.0, 1500.0, 200.0),
                (4.0, 3035.0, 1292.0, 149.0),
                (5.0, 2998.0, 1203.0, 120.0),
                (7.0, 2961.0, 1023.0, 86.0),
                (10.0, 2929.0, 804.0, 50.0),
                (14.0, 2898.0, 647.0, 27.0),
                (17.0, 2893.0, 554.0, 16.3),
                (20.0, 2891.0, 508.0, 14.3),
                (30.0, 2888.0, 417.0, 12.1),
                (50.0, 2888.0, 328.0, 10.9),
                (75.0, 2888.0, 272.0, 10.4),
                (100.0, 2888.0, 236.0, 10.1),
                (150.0, 2888.0, 188.0, 9.6),
                (200.0, 2888.0, 162.0, 9.2),
                (300.0, 2888.0, 129.0, 8.5),
                (400.0, 2888.0, 110.0, 7.9),
                (500.0, 2888.0, 97.0, 7.4),
                (600.0, 2897.0, 88.0, 7.05),
                (800.0, 2897.0, 88.0, 7.1),
            ]),
            r_g_int: 1.2,
            // Straight line through the curves for V_GS = −5 V of Fig. 17 and 18, 15 A to 40 A,
            // with the same slope at both temperatures. The table gives 4.5 V at 17 A, the figure
            // 4.7 V.
            body: Some(BodyDiode {
                v_f0: 4.1,
                v_f0_tc: -0.0033,
                r_f: 0.040,
                r_f_tc: 0.0,
                recovery: None,
            }),
            package: to_247_4(),
            source: navitas("G3R40MT12K", "1200V 34mΩ SiC MOSFET", "Rev 23/Aug",
                "p. 2 electrical characteristics; p. 4 Fig. 4; p. 6 Fig. 11 (estimated up to 10 V); p. 8 Fig. 17, 18; \
                 V_DS effect on the threshold fitted to p. 9 Fig. 22; package inductances assumed",
            ),
        },
        DetailedMosfet {
            id: "G3F25MT06K".into(),
            description: "GeneSiC 650 V, 20.5 mΩ (18 V) SiC MOSFET, TO-247-4. For 25 °C and small \
                          gate resistors: switching loss up to 50 % too low at 8 Ω and about 40 % at 175 °C"
                .into(),
            v_ds_max: 650.0,
            // Fig. 5, 25 °C.
            transfer: [
                TransferPoint {
                    v_gs: 7.67,
                    i_d: 17.0,
                },
                TransferPoint {
                    v_gs: 9.94,
                    i_d: 63.0,
                },
            ],
            alpha: 2.0,
            // Fig. 5: the 175 °C curve gives 5.80 V at 17 A and 8.07 V at 63 A.
            v_th_tc: -0.0125,
            mobility_exp: 0.0,
            lambda: 0.0,
            // Not in the datasheet.
            dibl: 0.0,
            v_gs_on: 18.0,
            r_ds_on_25: 20.5e-3,
            r_ds_on_tc: (27.0 / 20.5 - 1.0) / 150.0,
            // Fig. 12, up to 10 V estimated; the row at 400 V from the table.
            capacitances: capacitances(&[
                (0.0, 4200.0, 3000.0, 1000.0),
                (1.0, 3700.0, 2500.0, 550.0),
                (2.0, 3468.0, 1960.0, 298.0),
                (3.0, 3152.0, 1699.0, 190.0),
                (4.0, 3110.0, 1543.0, 158.0),
                (5.0, 3097.0, 1473.0, 141.0),
                (7.0, 3090.0, 1287.0, 105.0),
                (10.0, 3069.0, 1110.0, 74.6),
                (14.0, 3051.0, 915.0, 43.7),
                (17.0, 3044.0, 795.0, 30.7),
                (20.0, 3041.0, 723.0, 26.5),
                (30.0, 3034.0, 591.0, 21.2),
                (50.0, 3031.0, 463.0, 17.5),
                (75.0, 3027.0, 384.0, 15.5),
                (100.0, 3012.0, 334.0, 14.35),
                (150.0, 3012.0, 277.0, 13.0),
                (200.0, 2983.0, 243.0, 12.0),
                (300.0, 2983.0, 221.0, 11.9),
                (400.0, 2939.0, 212.0, 12.4),
                (500.0, 2953.0, 213.0, 13.5),
                (600.0, 2924.0, 211.0, 14.5),
            ]),
            r_g_int: 1.3,
            // Straight line through the curves for V_GS = −5 V of Fig. 18 and 19, 20 A to 80 A,
            // with the same slope at both temperatures.
            body: Some(BodyDiode {
                v_f0: 3.95,
                v_f0_tc: -0.0031,
                r_f: 0.028,
                r_f_tc: 0.0,
                recovery: None,
            }),
            package: to_247_4(),
            source: navitas("G3F25MT06K", "650 V 20.5 mΩ SiC MOSFET", "Rev 24/Aug",
                "p. 2 electrical characteristics; p. 5 Fig. 5; p. 6 Fig. 12 (estimated up to 10 V); p. 8 Fig. 18, 19; \
                 package inductances assumed",
            ),
        },
    ]
}
