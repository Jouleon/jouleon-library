//! # jouleon-library
//!
//! Component library. Phase 0 ships a few **generic example parts with illustrative values**
//! (not taken from any real datasheet) so that the CLI, MCP server and app have something to
//! calculate with. Phase 1 replaces this with a SQLite database and datasheet import.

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
    pub electrical: MosfetParams,
    /// Junction to case thermal model.
    pub z_th_jc: Foster,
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
}
