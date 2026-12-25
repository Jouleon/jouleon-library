//! Magnetic core materials: Steinmetz parameters with their fit conditions and provenance.
//!
//! A [`MagneticMaterial`] maps to `jouleon_core::losses::SteinmetzParams` (P_v in W/m³ with f
//! in Hz and B̂ in T). The loss model itself (Steinmetz / iGSE) lives in `jouleon-core`; this
//! module only stores the parameters, where they come from and where they are valid.
//!
//! The built-in library holds generic examples (`example-*`) with illustrative values that do not
//! come from any datasheet, then real materials and cores (`magnetics_parts.rs`). Real records are
//! added only with a datasheet source (title, manufacturer, revision, page or figure of the loss
//! curves the fit was made from); never with guessed values.

use jouleon_core::losses::{
    BsatPoint, CoreGeometry, DcBiasLossFactor, DesignMaterial, PermeabilityBias, SteinmetzParams,
    SteinmetzTemperature,
};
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
    /// Initial relative permeability μ_r (dimensionless, finite, ≥ 1) for the magnetics
    /// designer (`jouleon_core::losses::DesignMaterial`); optional, absent in older records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mu_r: Option<f64>,
    /// Saturation flux density B_sat(T) in T over the core temperature in °C (temperatures
    /// strictly increasing) for the designer; optional, empty in older records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b_sat: Vec<BsatPoint>,
    /// Roll-off of the permeability with the DC field strength (H in A/m); optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mu_bias: Option<PermeabilityBias>,
    /// Temperature factor c_T(T) of the core loss (T in °C, c_T = 1 at `fit_range.t_core`);
    /// optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steinmetz_t: Option<SteinmetzTemperature>,
    /// Measured core-loss factor over the DC field strength (H in A/m); optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bias_loss: Option<DcBiasLossFactor>,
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
        if let Some(b) = &self.mu_bias {
            b.validate().map_err(|e| bad("mu_bias", e.to_string()))?;
        }
        if let Some(st) = &self.steinmetz_t {
            st.validate()
                .map_err(|e| bad("steinmetz_t", e.to_string()))?;
        }
        if let Some(k) = &self.bias_loss {
            k.validate().map_err(|e| bad("bias_loss", e.to_string()))?;
        }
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

    /// The material for the magnetics designer, `jouleon_core::losses::DesignMaterial`
    /// (μ_r, B_sat(T), Steinmetz). [`LibraryError::MissingValue`] when μ_r or the B_sat table
    /// is not stored (never guessed); [`LibraryError::InvalidValue`] for values out of range.
    pub fn design_material(&self) -> Result<DesignMaterial, LibraryError> {
        self.validate()?;
        let missing = |field: &'static str| LibraryError::MissingValue {
            id: self.id.clone(),
            field,
        };
        let mu_r = self.mu_r.ok_or_else(|| missing("mu_r"))?;
        if self.b_sat.is_empty() {
            return Err(missing("b_sat"));
        }
        let m = DesignMaterial {
            mu_r,
            b_sat: self.b_sat.clone(),
            steinmetz: self.steinmetz,
            mu_bias: self.mu_bias.clone(),
            steinmetz_t: self.steinmetz_t,
            bias_loss: self.bias_loss.clone(),
        };
        m.validate().map_err(|e| LibraryError::InvalidValue {
            id: self.id.clone(),
            field: "mu_r/b_sat",
            message: e.to_string(),
        })?;
        Ok(m)
    }

    /// The core-loss parameters as `jouleon_core::losses::SteinmetzParams` (validated).
    pub fn steinmetz_params(&self) -> Result<SteinmetzParams, LibraryError> {
        self.validate()?;
        Ok(self.steinmetz)
    }
}

/// The built-in magnetic materials: examples, then real materials with their catalogue as source
/// (since 3.4.0: powder cores and one power ferrite of Magnetics, ids `magnetics-*`).
///
/// The examples have illustrative values, **not** a fit or a datasheet of any real material:
///
/// - `example-ferrite`: a generic MnZn power ferrite. k = 1.5 W/m³, α = 1.4, β = 2.5 (f in
///   Hz, B̂ in T) give P_v ≈ 47 kW/m³ at 100 kHz and 0.1 T; the values are chosen to be of the
///   usual order of magnitude of power ferrites near 100 °C. μ_r = 2000, B_sat = 0.49 T at
///   25 °C falling to 0.39 T at 100 °C.
/// - `example-powder`: a generic distributed-gap powder core material. μ_r = 60, B_sat = 1.0 T
///   at 25 °C and 0.95 T at 100 °C, k = 50 W/m³, α = 1.1, β = 2.1 (P_v ≈ 126 kW/m³ at
///   100 kHz and 0.1 T). Linear (no roll-off), so existing designs keep their values.
/// - `example-ferrite-thermal` (since v2.10.0): `example-ferrite` plus a core-loss temperature
///   factor c_T = 2 − 0.02·T + 1e-4·T² = 1 + 1e-4·(T − 100 °C)² (the ct0/ct1/ct2 form of the
///   Ferroxcube data handbook with a generic loss minimum at the fit temperature 100 °C:
///   c_T = 1.5625 at 25 °C, 1.04 at 120 °C) and a DC-bias loss factor 1, 1.3, 1.8, 2.6 at
///   H_dc = 0, 25, 50, 100 A/m (the rising shape of the Steinmetz premagnetisation graph of
///   Mühlethaler et al., IEEE TPEL 27(2) 2012; illustrative numbers).
/// - `example-powder-rolloff` (since v2.10.0): `example-powder` with the permeability roll-off
///   μ/μ_r = 1/(1 + (H/8000 A/m)²): the form `%μ = 1/(a + b·H^c)` of powder-core catalogue fits
///   (e.g. Magnetics Inc.) with half the permeability at 8 kA/m (≈ 100 Oe, the usual order
///   for μ = 60 powder); its curve B(H) = μ0·60·8000 A/m·atan(H/8000 A/m) tends to 0.95 T, consistent with the stored B_sat.
pub fn builtin_magnetic_materials() -> Vec<MagneticMaterial> {
    let mut v = base_magnetic_materials();
    let mut ferrite = v[0].clone();
    ferrite.id = "example-ferrite-thermal".into();
    ferrite.description = "Generic MnZn power ferrite with core-loss temperature and DC-bias \
                           factors (example values, not a real material)"
        .into();
    ferrite.steinmetz_t = Some(SteinmetzTemperature {
        ct0: 2.0,
        ct1: 0.02,
        ct2: 1e-4,
    });
    ferrite.bias_loss = Some(DcBiasLossFactor {
        h_dc: vec![0.0, 25.0, 50.0, 100.0],
        factor: vec![1.0, 1.3, 1.8, 2.6],
    });
    let mut powder = v[1].clone();
    powder.id = "example-powder-rolloff".into();
    powder.description = "Generic powder core material with permeability roll-off under DC \
                          bias (example values, not a real material)"
        .into();
    powder.mu_bias = Some(PermeabilityBias::Rolloff {
        h_half: 8000.0,
        exponent: 2.0,
    });
    v.push(ferrite);
    v.push(powder);
    v.extend(crate::magnetics_parts::materials());
    v
}

fn base_magnetic_materials() -> Vec<MagneticMaterial> {
    vec![
        MagneticMaterial {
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
            mu_r: Some(2000.0),
            b_sat: vec![
                BsatPoint {
                    t: 25.0,
                    b_sat: 0.49,
                },
                BsatPoint {
                    t: 100.0,
                    b_sat: 0.39,
                },
            ],
            mu_bias: None,
            steinmetz_t: None,
            bias_loss: None,
            source: builtin_example_source(),
        },
        MagneticMaterial {
            id: "example-powder".into(),
            description: "Generic powder core material, distributed gap (example values, not a \
                          real material)"
                .into(),
            material_type: "powder".into(),
            steinmetz: SteinmetzParams {
                k: 50.0,
                alpha: 1.1,
                beta: 2.1,
            },
            fit_range: SteinmetzFitRange {
                f_min: 10e3,
                f_max: 300e3,
                b_peak_min: 0.01,
                b_peak_max: 0.5,
                t_core: 100.0,
            },
            mu_r: Some(60.0),
            b_sat: vec![
                BsatPoint {
                    t: 25.0,
                    b_sat: 1.0,
                },
                BsatPoint {
                    t: 100.0,
                    b_sat: 0.95,
                },
            ],
            mu_bias: None,
            steinmetz_t: None,
            bias_loss: None,
            source: builtin_example_source(),
        },
    ]
}

/// Finds a magnetic material in the built-in library by id.
pub fn find_magnetic_material(id: &str) -> Option<MagneticMaterial> {
    builtin_magnetic_materials()
        .into_iter()
        .find(|m| m.id == id)
}

/// A magnetic core shape of the library: effective parameters and winding window (SI) for the
/// magnetics designer (`jouleon_core::losses::CoreGeometry`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MagneticCore {
    /// Unique library id, e.g. `"example-toroid"`.
    pub id: String,
    /// Human readable description.
    pub description: String,
    /// Shape family, e.g. "toroid", "EE", "ETD", "PQ".
    pub shape: String,
    /// Effective parameters A_e (m²), l_e (m), V_e (m³), window A_w (m²), window height h_w
    /// (m), mean length per turn (m) and surface area (m²); ranges as stated on
    /// `CoreGeometry`.
    pub geometry: CoreGeometry,
    /// Where the values come from. Required; there is no default.
    pub source: Source,
}

impl MagneticCore {
    /// Returns `true` if this is a generic example core (source kind `example`).
    pub fn is_example(&self) -> bool {
        self.source.is_example()
    }

    /// Provenance rules of every record (see [`crate::Switch::validate`]) plus the ranges of
    /// `CoreGeometry` ([`LibraryError::InvalidValue`]).
    pub fn validate(&self) -> Result<(), LibraryError> {
        validate_provenance(&self.id, &self.description, &self.source)?;
        self.geometry
            .validate()
            .map_err(|e| LibraryError::InvalidValue {
                id: self.id.clone(),
                field: "geometry",
                message: e.to_string(),
            })
    }

    /// The geometry as `jouleon_core::losses::CoreGeometry` (validated).
    pub fn core_geometry(&self) -> Result<CoreGeometry, LibraryError> {
        self.validate()?;
        Ok(self.geometry)
    }

    /// Default of the designer's fringing switch for this shape: `false` for a toroid
    /// (shape "toroid", case-insensitive), `true` otherwise. McLyman's fringing factor
    /// (`jouleon_core::losses::fringing_factor`) uses the window length G, which is not
    /// defined for a toroid (`jouleon_core::losses::AirGap::fringing`, core module
    /// documentation "Fringing factor"). With l_g = 0 the switch has no effect. For a cut
    /// toroid F = 1 underestimates L and B̂, i.e. it is not conservative for saturation;
    /// switch fringing on there only with a better G of your own.
    pub fn fringing_by_default(&self) -> bool {
        !self.shape.eq_ignore_ascii_case("toroid")
    }
}

/// The built-in magnetic cores: examples, then real cores with their catalogue as source (since
/// 3.4.0: powder toroids, E cores and ferrite PQ cores of Magnetics, ids `magnetics-*`).
///
/// The examples are generic shapes with illustrative dimensions, **not** a datasheet of any real
/// part:
///
/// - `example-toroid`: toroid 27 mm × 14 mm × 11 mm (outer diameter, inner diameter, height);
///   the values are `CoreGeometry::toroid(27e-3, 14e-3, 11e-3)` (IEC 60205 constants).
/// - `example-ee-core`: a generic EE core pair, A_e = 83 mm², l_e = 74 mm, V_e = A_e·l_e,
///   A_w = 170 mm², h_w = 20 mm, MLT = 56 mm, surface 50 cm².
pub fn builtin_magnetic_cores() -> Vec<MagneticCore> {
    let mut v = vec![
        MagneticCore {
            id: "example-toroid".into(),
            description: "Generic toroid 27 x 14 x 11 mm (example values, not a real part)".into(),
            shape: "toroid".into(),
            geometry: CoreGeometry {
                a_e: 6.898_431_601_792_467e-5,
                l_e: 0.059_995_397_211_934_56,
                v_e: 4.138_741_440_889_010_5e-6,
                a_w: 1.539_380_400_258_998_6e-4,
                h_w: 0.043_982_297_150_257_1,
                mlt: 0.035,
                a_surface: 0.002_254_092_728_950_677,
            },
            source: builtin_example_source(),
        },
        MagneticCore {
            id: "example-ee-core".into(),
            description: "Generic EE core pair (example values, not a real part)".into(),
            shape: "EE".into(),
            geometry: CoreGeometry {
                a_e: 83e-6,
                l_e: 74e-3,
                v_e: 83e-6 * 74e-3,
                a_w: 170e-6,
                h_w: 20e-3,
                mlt: 56e-3,
                a_surface: 5.0e-3,
            },
            source: builtin_example_source(),
        },
    ];
    v.extend(crate::magnetics_parts::cores());
    v
}

/// Finds a magnetic core in the built-in library by id.
pub fn find_magnetic_core(id: &str) -> Option<MagneticCore> {
    builtin_magnetic_cores().into_iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{builtin, builtin_igbts, find, find_igbt};

    #[test]
    fn builtin_materials_are_valid_with_unique_ids() {
        let all = builtin_magnetic_materials();
        for m in &all {
            m.validate().unwrap();
            // An example, or a real material with its datasheet.
            assert_ne!(m.is_example(), m.source.datasheet().is_some());
            assert_eq!(m.is_example(), m.id.starts_with("example-"));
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
    fn design_materials_map_and_missing_values_are_errors() {
        for m in builtin_magnetic_materials() {
            let d = m.design_material().unwrap();
            assert_eq!(Some(d.mu_r), m.mu_r);
            assert_eq!(d.b_sat, m.b_sat);
            assert_eq!(d.steinmetz, m.steinmetz);
        }
        let mut m = find_magnetic_material("example-ferrite").unwrap();
        m.b_sat.clear();
        assert!(matches!(
            m.design_material(),
            Err(LibraryError::MissingValue { field: "b_sat", .. })
        ));
        m.mu_r = None;
        assert!(matches!(
            m.design_material(),
            Err(LibraryError::MissingValue { field: "mu_r", .. })
        ));
        let mut m = find_magnetic_material("example-ferrite").unwrap();
        m.mu_r = Some(0.5);
        assert!(matches!(
            m.design_material(),
            Err(LibraryError::InvalidValue { .. })
        ));
    }

    #[test]
    fn older_records_without_design_fields_still_parse() {
        let m = find_magnetic_material("example-ferrite").unwrap();
        let mut v = serde_json::to_value(&m).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("mu_r");
        o.remove("b_sat");
        let old: MagneticMaterial = serde_json::from_value(v).unwrap();
        assert_eq!(old.mu_r, None);
        assert!(old.b_sat.is_empty());
        old.validate().unwrap();
    }

    #[test]
    fn builtin_cores_are_valid_with_unique_ids() {
        let all = builtin_magnetic_cores();
        for c in &all {
            c.validate().unwrap();
            c.core_geometry().unwrap();
            assert_ne!(c.is_example(), c.source.datasheet().is_some());
            assert_eq!(c.is_example(), c.id.starts_with("example-"));
            assert_eq!(all.iter().filter(|o| o.id == c.id).count(), 1);
            assert!(find(&c.id).is_none() && find_igbt(&c.id).is_none());
            assert!(find_magnetic_material(&c.id).is_none());
        }
        // The stored toroid equals the core's IEC 60205 toroid formula for its dimensions.
        let t = find_magnetic_core("example-toroid").unwrap().geometry;
        let g = CoreGeometry::toroid(27e-3, 14e-3, 11e-3).unwrap();
        for (a, b) in [
            (t.a_e, g.a_e),
            (t.l_e, g.l_e),
            (t.v_e, g.v_e),
            (t.a_w, g.a_w),
            (t.h_w, g.h_w),
            (t.mlt, g.mlt),
            (t.a_surface, g.a_surface),
        ] {
            assert!((a / b - 1.0).abs() < 1e-12, "{a} vs {b}");
        }
        let mut bad = find_magnetic_core("example-ee-core").unwrap();
        bad.geometry.a_w = 0.0;
        assert!(matches!(
            bad.validate(),
            Err(LibraryError::InvalidValue {
                field: "geometry",
                ..
            })
        ));
        let mut c = find_magnetic_core("example-ee-core").unwrap();
        let s = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<MagneticCore>(&s).unwrap(), c);
        c.id = "ee32".into();
        assert!(c.validate().is_err());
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

    #[test]
    fn toroid_has_no_fringing_by_default() {
        let cores = builtin_magnetic_cores();
        let by = |id: &str| {
            cores
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .fringing_by_default()
        };
        assert!(!by("example-toroid"));
        assert!(by("example-ee-core"));
    }
}
