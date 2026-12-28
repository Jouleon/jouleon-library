//! Limits of the harmonic currents at the public mains: IEC 61000-3-2 (up to 16 A per phase) and
//! IEC 61000-3-12 (above 16 A and up to 75 A per phase).
//!
//! A [`HarmonicLimit`] is a `jouleon_core::mains::HarmonicTable` with a name, the range of the input
//! current and a source. The standards are sold; the values were read in public documents that print
//! the same tables (UN Regulation No. 10, which takes them over for charging vehicles, and guides of
//! manufacturers of power analysers, lecture slides). Which class or table applies to a product, and whether the
//! standard applies at all, is not decided here.

use jouleon_core::mains::{HarmonicBasis, HarmonicRow, HarmonicTable, OrderLimit};
use serde::{Deserialize, Serialize};

use crate::{LibraryError, LimitSource};

/// Limits of the harmonic currents of a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HarmonicLimit {
    /// Unique id, e.g. `iec61000-3-2-class-a`.
    pub id: String,
    /// Name of the standard with class or table, e.g. `IEC 61000-3-2, class A`.
    pub name: String,
    /// Input current per phase in A (RMS) for which the standard is made: above the first, up to and
    /// including the second value.
    pub input_current: [f64; 2],
    /// The limits.
    pub table: HarmonicTable,
    /// What the limits are for, and what to check before using them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Where the values come from.
    pub source: LimitSource,
}

impl HarmonicLimit {
    /// Checks the record: id, name and source not blank, an input current range 0 ≤ from < to, a valid
    /// table (`HarmonicTable::validate`).
    ///
    /// Errors: [`LibraryError::EmptyField`], [`LibraryError::InvalidValue`].
    pub fn validate(&self) -> Result<(), LibraryError> {
        let texts = [
            ("id", &self.id),
            ("name", &self.name),
            ("source.document", &self.source.document),
            ("source.publisher", &self.source.publisher),
            ("source.section", &self.source.section),
        ];
        if let Some((field, _)) = texts.iter().find(|(_, t)| t.trim().is_empty()) {
            return Err(LibraryError::EmptyField {
                id: self.id.clone(),
                field,
            });
        }
        let invalid = |field, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        let [from, to] = self.input_current;
        if !(from >= 0.0 && from < to && to.is_finite()) {
            return Err(invalid(
                "input_current",
                format!("must be a range from >= 0 A, got {from} A to {to} A"),
            ));
        }
        self.table
            .validate()
            .map_err(|e| invalid("table", e.to_string()))
    }
}

fn order(order: u32, value: f64) -> OrderLimit {
    OrderLimit {
        order,
        value,
        at_most: None,
    }
}

fn one_row(basis: HarmonicBasis, orders: Vec<OrderLimit>) -> HarmonicTable {
    HarmonicTable {
        basis,
        rows: vec![HarmonicRow {
            r_sce: None,
            orders,
            thc: None,
            pwhc: None,
        }],
    }
}

/// Class A in A: the listed orders, 0.15 A·15/n for the odd ones from 15 and 0.23 A·8/n for the even ones
/// from 8.
fn class_a(n: u32) -> f64 {
    match n {
        2 => 1.08,
        3 => 2.30,
        4 => 0.43,
        5 => 1.14,
        6 => 0.30,
        7 => 0.77,
        9 => 0.40,
        11 => 0.33,
        13 => 0.21,
        n if n % 2 == 1 => 0.15 * 15.0 / f64::from(n),
        n => 0.23 * 8.0 / f64::from(n),
    }
}

/// Class C in shares of the fundamental current. Order 3 has 27 % since edition 5.1 (2020); before, it was
/// 30 % times the power factor.
fn class_c() -> Vec<OrderLimit> {
    let mut orders = vec![
        order(2, 0.02),
        order(3, 0.27),
        order(5, 0.10),
        order(7, 0.07),
        order(9, 0.05),
    ];
    orders.extend((11..=39).step_by(2).map(|n| order(n, 0.03)));
    orders
}

/// Class D in A/W, bounded by class A.
fn class_d() -> Vec<OrderLimit> {
    let value = |n: u32| match n {
        3 => 3.4e-3,
        5 => 1.9e-3,
        7 => 1.0e-3,
        9 => 0.5e-3,
        11 => 0.35e-3,
        n => 3.85e-3 / f64::from(n),
    };
    let limit = |n| OrderLimit {
        at_most: Some(class_a(n)),
        ..order(n, value(n))
    };
    (3..=39).step_by(2).map(limit).collect()
}

/// Rows of IEC 61000-3-12 from the printed percentages: R_sce, the odd `orders`, THC and PWHC. The even
/// orders up to 12 have 16/n percent.
fn by_ratio<const N: usize>(odd: [u32; N], rows: &[(f64, [f64; N], f64, f64)]) -> Vec<HarmonicRow> {
    let row = |&(r_sce, values, thc, pwhc): &(f64, [f64; N], f64, f64)| {
        let mut orders: Vec<OrderLimit> = (2..=12)
            .step_by(2)
            .map(|n| order(n, 0.16 / f64::from(n)))
            .chain(odd.iter().zip(values).map(|(n, v)| order(*n, v / 100.0)))
            .collect();
        orders.sort_by_key(|o| o.order);
        HarmonicRow {
            r_sce: Some(r_sce),
            orders,
            thc: Some(thc / 100.0),
            pwhc: Some(pwhc / 100.0),
        }
    };
    rows.iter().map(row).collect()
}

/// The built-in limits: classes A to D of IEC 61000-3-2 and, of IEC 61000-3-12, the tables for equipment
/// other than balanced three-phase equipment and for balanced three-phase equipment.
pub fn builtin_harmonic_limits() -> Vec<HarmonicLimit> {
    let regulation = |table: &str| LimitSource {
        document: "UN Regulation No. 10 (Official Journal of the EU L 41, 17.2.2017, 2017/260)"
            .into(),
        publisher: "United Nations Economic Commission for Europe".into(),
        section: table.into(),
        url: "https://eur-lex.europa.eu/eli/reg/2017/260/oj/eng/pdf".into(),
    };
    let guide = |section: &str| LimitSource {
        document:
            "Electromagnetic Compatibility (EMC) Low-Frequency Standards (lecture slides, no \
                   date)"
                .into(),
        publisher: "University of Campinas (UNICAMP), Brazil".into(),
        section: section.into(),
        url: "https://site.fee.unicamp.br/sites/default/files/uploads/antenor/Giorgio/IEC.pdf"
            .into(),
    };
    let edition = "Check the edition of the standard that applies.";
    let up_to_16 = |class: &str, table, note: &str, source| HarmonicLimit {
        id: format!("iec61000-3-2-class-{}", class.to_lowercase()),
        name: format!("IEC 61000-3-2, class {class}"),
        input_current: [0.0, 16.0],
        table,
        note: format!("{note} {edition}"),
        source,
    };
    let above_16 = |id: &str, name: &str, rows, note: &str, source| HarmonicLimit {
        id: format!("iec61000-3-12-{id}"),
        name: format!("IEC 61000-3-12, {name}"),
        input_current: [16.0, 75.0],
        table: HarmonicTable {
            // The reference current of edition 2 (2011), 3.12; edition 1 had the fundamental.
            basis: HarmonicBasis::Rms,
            rows,
        },
        note: format!(
            "{note} Higher limits exist under further conditions, e.g. for the phase of the 5th \
             harmonic; they are not in this table. {edition}"
        ),
        source,
    };
    let every = |factor: f64| {
        let orders = (2..=40).map(|n| order(n, factor * class_a(n))).collect();
        one_row(HarmonicBasis::Current, orders)
    };
    vec![
        up_to_16(
            "A",
            every(1.0),
            "Balanced three-phase equipment and everything that is not in class B, C or D.",
            regulation("Table 3, p. L 41/14"),
        ),
        up_to_16(
            "B",
            every(1.5),
            "Portable tools. The limits are 1.5 times those of class A \
             (https://en.wikipedia.org/wiki/IEC_61000-3-2).",
            guide("p. 4 (portable tools), p. 5 (class A values)"),
        ),
        up_to_16(
            "C",
            one_row(HarmonicBasis::Fundamental, class_c()),
            "Lighting equipment above 25 W. The 3rd harmonic has 27 % since edition 5.1 of 2020 (AMETEK \
             CTS, Technical Note 0112, \"Changes to IEC 61000-3-2 AMD1 ED5\"); older editions have 30 % \
             times the power factor.",
            guide("p. 4 and p. 6, class C, without the 3rd harmonic"),
        ),
        up_to_16(
            "D",
            one_row(HarmonicBasis::Power, class_d()),
            "Personal computers, monitors and television sets from 75 W to 600 W.",
            guide("p. 4 and p. 7, class D"),
        ),
        above_16(
            "single-phase",
            "other than balanced three-phase",
            by_ratio(
                [3, 5, 7, 9, 11, 13],
                &[
                    (33.0, [21.6, 10.7, 7.2, 3.8, 3.1, 2.0], 23.0, 23.0),
                    (66.0, [24.0, 13.0, 8.0, 5.0, 4.0, 3.0], 26.0, 26.0),
                    (120.0, [27.0, 15.0, 10.0, 6.0, 5.0, 4.0], 30.0, 30.0),
                    (250.0, [35.0, 20.0, 13.0, 9.0, 8.0, 6.0], 40.0, 40.0),
                    (350.0, [41.0, 24.0, 15.0, 12.0, 10.0, 8.0], 47.0, 47.0),
                ],
            ),
            "Single-phase, two-phase and unbalanced three-phase equipment.",
            regulation("Table 4, p. L 41/15"),
        ),
        above_16(
            "three-phase",
            "balanced three-phase",
            by_ratio(
                [5, 7, 11, 13],
                &[
                    (33.0, [10.7, 7.2, 3.1, 2.0], 13.0, 22.0),
                    (66.0, [14.0, 9.0, 5.0, 3.0], 16.0, 25.0),
                    (120.0, [19.0, 12.0, 7.0, 4.0], 22.0, 26.0),
                    (250.0, [31.0, 20.0, 12.0, 7.0], 37.0, 38.0),
                    (350.0, [40.0, 25.0, 15.0, 10.0], 48.0, 46.0),
                ],
            ),
            "Balanced three-phase equipment. The PWHC limit for R_sce = 120 is 26 % as in edition 2.0 \
             (Yokogawa IM 761922-05E, p. 1-9); the source of the other values prints 28 % (edition \
             1.0).",
            regulation("Table 5, p. L 41/15"),
        ),
    ]
}

/// The built-in limit with the id `id`.
pub fn find_harmonic_limit(id: &str) -> Option<HarmonicLimit> {
    builtin_harmonic_limits().into_iter().find(|l| l.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jouleon_core::mains::MainsOperation;

    /// Limits in A for 10 A, 2 kW and the orders of `want`.
    fn check(id: &str, r_sce: Option<f64>, want: &[(usize, f64)]) {
        let l = find_harmonic_limit(id).unwrap();
        let operation = MainsOperation {
            i_1: 10.0,
            i_rms: 10.0,
            p: 2000.0,
            r_sce,
        };
        let c = l.table.compare(&[10.0], &operation).unwrap();
        for (n, limit) in want {
            let got = c.orders[n - 2].limit.unwrap();
            assert!((got - limit).abs() < 1e-9, "{id}, order {n}: {got} {limit}");
        }
    }

    /// Printed values of the tables, typed in again.
    #[test]
    fn values_of_the_tables() {
        let a = [
            (3, 2.30),
            (5, 1.14),
            (7, 0.77),
            (9, 0.40),
            (11, 0.33),
            (13, 0.21),
            (15, 0.15),
            (25, 0.09),
            (2, 1.08),
            (4, 0.43),
            (6, 0.30),
            (8, 0.23),
            (40, 0.046),
        ];
        check("iec61000-3-2-class-a", None, &a);
        check("iec61000-3-2-class-b", None, &a.map(|(n, l)| (n, 1.5 * l)));
        let c = [
            (2, 0.2),
            (3, 2.7),
            (5, 1.0),
            (7, 0.7),
            (9, 0.5),
            (11, 0.3),
            (39, 0.3),
        ];
        check("iec61000-3-2-class-c", None, &c);
        // 2 kW: class A bounds class D everywhere (3.4 mA/W·2 kW = 6.8 A).
        check(
            "iec61000-3-2-class-d",
            None,
            &[(3, 2.30), (5, 1.14), (39, 0.15 * 15.0 / 39.0)],
        );

        let single = "iec61000-3-12-single-phase";
        check(
            single,
            None,
            &[(2, 0.8), (3, 2.16), (4, 0.4), (5, 1.07), (13, 0.2)],
        );
        check(
            single,
            Some(120.0),
            &[(3, 2.7), (5, 1.5), (7, 1.0), (9, 0.6), (11, 0.5), (13, 0.4)],
        );
        check(single, Some(1000.0), &[(3, 4.1), (13, 0.8)]);
        let three = "iec61000-3-12-three-phase";
        check(three, None, &[(5, 1.07), (7, 0.72), (11, 0.31), (13, 0.2)]);
        check(
            three,
            Some(185.0),
            &[(5, 2.5), (7, 1.6), (11, 0.95), (13, 0.55)],
        );
    }

    /// Class D for 300 W: 3.4, 1.9, 1.0, 0.5, 0.35 mA/W and 3.85/n mA/W.
    #[test]
    fn class_d_per_watt() {
        let l = find_harmonic_limit("iec61000-3-2-class-d").unwrap();
        let operation = MainsOperation {
            i_1: 2.0,
            i_rms: 2.5,
            p: 300.0,
            r_sce: None,
        };
        let c = l.table.compare(&[2.0], &operation).unwrap();
        for (n, want) in [
            (3, 1.02),
            (5, 0.57),
            (7, 0.3),
            (9, 0.15),
            (11, 0.105),
            (13, 1.155 / 13.0),
        ] {
            assert!((c.orders[n - 2].limit.unwrap() - want).abs() < 1e-12);
        }
        assert_eq!(c.orders[0].limit, None);
    }

    #[test]
    fn built_in_limits_are_valid() {
        let all = builtin_harmonic_limits();
        assert_eq!(all.len(), 6);
        for (k, l) in all.iter().enumerate() {
            l.validate().unwrap();
            assert!(all[..k].iter().all(|o| o.id != l.id));
            let json = serde_json::to_string(l).unwrap();
            assert_eq!(&serde_json::from_str::<HarmonicLimit>(&json).unwrap(), l);
        }
        assert!(find_harmonic_limit("nothing").is_none());
        let mut l = all[0].clone();
        l.input_current = [16.0, 16.0];
        assert!(l.validate().is_err());
        let mut l = all[0].clone();
        l.source.section.clear();
        assert!(l.validate().is_err());
        let mut l = all[0].clone();
        l.table.rows.clear();
        assert!(l.validate().is_err());
    }
}
