//! Magnetic core materials: Steinmetz parameters with their fit conditions and provenance.
//!
//! A [`MagneticMaterial`] maps to `jouleon_core::losses::SteinmetzParams` (P_v in W/m³ with f
//! in Hz and B̂ in T). The loss model itself (Steinmetz / iGSE) lives in `jouleon-core`; this
//! module only stores the parameters, where they come from and where they are valid.
//!
//! The built-in library holds one generic example material, `example-ferrite`, with
//! illustrative values that do not come from any datasheet. Real materials are added only with
//! a datasheet source (title, manufacturer, revision, page or figure of the loss curves the fit
//! was made from); never with guessed values.

use jouleon_core::losses::SteinmetzParams;
use serde::{Deserialize, Serialize};

use crate::{builtin_example_source, validate_provenance, LibraryError, Source};

/// Conditions under which a Steinmetz fit is valid (all SI, temperature in °C).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteinmetzFitRange {
    /// Lowest frequency of the fit in Hz (finite, > 0).
    pub f_min: f64,
    /// Highest frequency of the fit in Hz (finite, ≥ `f_min`).
    pub f_max: f64,
    /// Lowest peak flux density of the fit in T (finite, ≥ 0).
    pub b_peak_min: f64,
    /// Highest peak flux density of the fit in T (finite, ≥ `b_peak_min`).
    pub b_peak_max: f64,
    /// Core temperature of the loss curves in °C (finite, > −273.15).
    pub t_core: f64,
}

/// A magnetic core material of the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MagneticMaterial {
    /// Unique library id, e.g. `"example-ferrite"`.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Material class, e.g. "MnZn ferrite", "powder", "nanocrystalline".
    pub material_type: String,
    /// Steinmetz parameters (k in W/m³ with f in Hz and B̂ in T, α, β dimensionless).
    pub steinmetz: SteinmetzParams,
    /// Frequency, flux-density and temperature range of the fit.
    pub fit_range: SteinmetzFitRange,
    /// Where the values come from. Required; there is no default.
    pub source: Source,
}

impl MagneticMaterial {
    /// Returns `true` if this is a generic example material (source kind `example`).
    pub fn is_example(&self) -> bool {
        self.source.is_example()
    }

    /// Provenance rules of every record (see [`crate::Switch::validate`]) plus the ranges
    /// stated on [`SteinmetzParams`] and [`SteinmetzFitRange`]
    /// ([`LibraryError::InvalidValue`]).
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        let bad = |field: &'static str, message: String| LibraryError::InvalidValue {
            id: self.id.clone(),
            field,
            message,
        };
        self.steinmetz
            .validate()
            .map_err(|e| bad("steinmetz", e.to_string()))?;
        let r = &self.fit_range;
        let ok = r.f_min.is_finite()
            && r.f_min > 0.0
            && r.f_max.is_finite()
            && r.f_max >= r.f_min
            && r.b_peak_min.is_finite()
            && r.b_peak_min >= 0.0
            && r.b_peak_max.is_finite()
            && r.b_peak_max >= r.b_peak_min
            && r.t_core.is_finite()
            && r.t_core > -273.15;
        if !ok {
            return Err(bad(
                "fit_range",
                format!("ranges must be finite, ordered and f_min > 0, got {r:?}"),
            ));
        }
        Ok(())
    }

    /// The fit range as the core's `jouleon_core::losses::SteinmetzFitRange` (for its
    /// validity warnings): frequency and peak flux-density bounds as stored; no temperature
    /// bounds, because the library states the single temperature `t_core` of the loss curves,
    /// not a range (validated first).
    pub fn core_fit_range(&self) -> Result<jouleon_core::losses::SteinmetzFitRange, LibraryError> {
        self.validate()?;
        let r = &self.fit_range;
        Ok(jouleon_core::losses::SteinmetzFitRange {
            f_min: Some(r.f_min),
            f_max: Some(r.f_max),
            b_peak_min: Some(r.b_peak_min),
            b_peak_max: Some(r.b_peak_max),
            t_min: None,
            t_max: None,
        })
    }

    /// The core-loss parameters as `jouleon_core::losses::SteinmetzParams` (validated).
    pub fn steinmetz_params(&self) -> Result<SteinmetzParams, LibraryError> {
        self.validate()?;
        Ok(self.steinmetz)
    }
}

/// The built-in magnetic materials (illustrative example values only).
///
/// - `example-ferrite`: a generic MnZn power ferrite. k = 1.5 W/m³, α = 1.4, β = 2.5 (f in
///   Hz, B̂ in T) give P_v ≈ 47 kW/m³ at 100 kHz and 0.1 T; the values are chosen to be of the
///   usual order of magnitude of power ferrites near 100 °C and are **not** a fit of any real
///   material.
pub fn builtin_magnetic_materials() -> Vec<MagneticMaterial> {
    vec![MagneticMaterial {
        id: "example-ferrite".into(),
        description: "Generic MnZn power ferrite (example values, not a real material)".into(),
        material_type: "MnZn ferrite".into(),
        steinmetz: SteinmetzParams {
            k: 1.5,
            alpha: 1.4,
            beta: 2.5,
        },
        fit_range: SteinmetzFitRange {
            f_min: 20e3,
            f_max: 500e3,
            b_peak_min: 0.02,
            b_peak_max: 0.3,
            t_core: 100.0,
        },
        source: builtin_example_source(),
    }]
}

/// Finds a magnetic material in the built-in library by id.
pub fn find_magnetic_material(id: &str) -> Option<MagneticMaterial> {
    builtin_magnetic_materials()
        .into_iter()
        .find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{builtin, builtin_igbts, find, find_igbt};

    #[test]
    fn builtin_materials_are_valid_examples_with_unique_ids() {
        let all = builtin_magnetic_materials();
        for m in &all {
            m.validate().unwrap();
            assert!(m.is_example());
            assert!(m.id.starts_with("example-"));
            assert!(m.description.to_lowercase().contains("example"));
            assert_eq!(all.iter().filter(|o| o.id == m.id).count(), 1);
            // Ids are unique across device classes.
            assert!(find(&m.id).is_none() && find_igbt(&m.id).is_none());
        }
        assert!(builtin()
            .iter()
            .all(|s| find_magnetic_material(&s.id).is_none()));
        assert!(builtin_igbts()
            .iter()
            .all(|s| find_magnetic_material(&s.id).is_none()));
    }

    #[test]
    fn example_ferrite_maps_to_the_stored_steinmetz_parameters() {
        let m = find_magnetic_material("example-ferrite").unwrap();
        let p = m.steinmetz_params().unwrap();
        assert_eq!(
            p,
            SteinmetzParams {
                k: 1.5,
                alpha: 1.4,
                beta: 2.5
            }
        );
        // Order of magnitude stated in the doc comment, by hand: 1.5 · (1e5)^1.4 · 0.1^2.5
        // = 1.5 · 1e7 · 3.1623e-3 = 4.743e4 W/m³; the core's sine loss must reproduce the
        // original Steinmetz equation.
        let p_v = p.p_v_sine(100e3, 0.1).unwrap();
        assert!((p_v / 4.743_416_5e4 - 1.0).abs() < 1e-6, "{p_v}");
        assert!(find_magnetic_material("ferrite").is_none());
    }

    #[test]
    fn invalid_records_are_rejected() {
        let good = find_magnetic_material("example-ferrite").unwrap();
        let mut m = good.clone();
        m.steinmetz.k = 0.0;
        assert!(matches!(
            m.validate(),
            Err(LibraryError::InvalidValue {
                field: "steinmetz",
                ..
            })
        ));
        let mut m = good.clone();
        m.fit_range.f_max = 1.0;
        assert!(matches!(
            m.steinmetz_params(),
            Err(LibraryError::InvalidValue {
                field: "fit_range",
                ..
            })
        ));
        let mut m = good.clone();
        m.id = "n87".into();
        assert!(matches!(
            m.validate(),
            Err(LibraryError::ExampleNotNamedAsExample { .. })
        ));
        let mut m = good;
        m.description = "Generic ferrite".into();
        assert!(matches!(
            m.validate(),
            Err(LibraryError::ExampleDescriptionMissingMarker { .. })
        ));
    }

    #[test]
    fn record_serde_round_trip_is_lossless() {
        let m = find_magnetic_material("example-ferrite").unwrap();
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<MagneticMaterial>(&s).unwrap(), m);
        // A record without a source does not parse.
        let mut v: serde_json::Value = serde_json::from_str(&s).unwrap();
        v.as_object_mut().unwrap().remove("source");
        assert!(serde_json::from_value::<MagneticMaterial>(v).is_err());
    }
}
