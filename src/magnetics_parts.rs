//! Built-in magnetic materials and cores of a real manufacturer (Magnetics, division of Spang &
//! Co.). The numbers in the tables are those of the catalogues, in the units printed there; the
//! functions convert them to SI. What the catalogues do not state is derived or assumed, and the
//! description of the record says so.
//!
//! # Materials
//!
//! - Powder cores: core loss `P = a·B^b·f^c` (mW/cm³, B peak in T, f in kHz; powder core
//!   catalogue p. 109/110) and permeability under DC bias `%μ = 1/(0.01 + b·H^c)` (H in Oe, p. 63
//!   and 64) are the fit formulas of the manufacturer. In SI: k = a·10³·(10⁻³)^c, α = c, β = b,
//!   and `PermeabilityBias::Rolloff` with exponent c and h_half = (0.01/b)^(1/c) Oe. The
//!   catalogue calls the bias fit valid for the range of its graphs (10 to 800 or 1000 Oe, down
//!   to 30 % of μ_i); beyond that it is extrapolated.
//! - B_sat of the powder materials is the value of the table on p. 10, which states no
//!   temperature. The catalogue also states none for the loss curves. Both are stored at 25 °C.
//!   The manufacturer's note "Effects of Temperature on Core Loss of Alloy Powder Cores" calls a
//!   change of about 20 % up to 120 °C typical.
//! - Ferrite R: the manufacturer prints no fit formula, so k, α and β are a least-squares fit of
//!   ours to the straight 25, 100 and 200 kHz lines (100 °C) of the ferrite catalogue p. 5, within
//!   −5 % and +7 % of the lines. The 500 kHz line is steeper in f and is left out. The
//!   temperature factor is a parabola through the loss table of p. 3 (25, 60, 100, 120 °C at
//!   25 kHz/200 mT and 100 kHz/100 mT).
//!
//! # Cores
//!
//! A_e, l_e and V_e are catalogue values. See [`Toroid`], [`ECore`] and [`PqCore`] for the winding
//! window, the mean length per turn and the surface.

use jouleon_core::losses::{
    BsatPoint, CoreGeometry, PermeabilityBias, SteinmetzParams, SteinmetzTemperature,
};

use crate::magnetics::{MagneticCore, MagneticMaterial, SteinmetzFitRange};
use crate::provenance::{DatasheetRef, ExtractedBy, Source};

/// Person who compared the values with the catalogues.
const REVIEWER: &str = "Lukas";

/// A/m per Oe: 1000/(4π).
const OERSTED: f64 = 1e3 / (4.0 * std::f64::consts::PI);

fn source(title: &str, revision: &str, page: &str, url: &str) -> Source {
    Source::Datasheet(DatasheetRef {
        title: title.into(),
        manufacturer: "Magnetics (Spang & Company)".into(),
        document_number: None,
        revision: revision.into(),
        page: page.into(),
        url: Some(format!("https://www.mag-inc.com/Media/Magnetics/{url}")),
        extracted_by: ExtractedBy::AiImport {
            reviewer: REVIEWER.into(),
        },
    })
}

/// Powder core catalogue; the file is dated, the catalogue itself has no revision.
fn powder_catalog(page: &str) -> Source {
    source(
        "Powder Cores Catalog",
        "2025 (file of 2025-04-23)",
        page,
        "File-Library/Product%20Literature/Powder%20Core%20Literature/\
         Magnetics-Powder-Core-Catalog.pdf",
    )
}

fn ferrite_catalog(page: &str) -> Source {
    source(
        "Ferrite Cores Catalog",
        "6-2025",
        page,
        "File-Library/Product%20Literature/Ferrite%20Literature/\
         Magnetics-Feritte-Catalog-6-2025.pdf",
    )
}

/// One powder material and permeability as the catalogue prints it.
struct Powder {
    id: &'static str,
    /// Trade name and alloy.
    name: &'static str,
    /// "toroids" or "E, U and EER cores": the catalogue has fits of their own for the shapes.
    shapes: &'static str,
    mu: f64,
    /// Saturation flux density in T (p. 10).
    b_sat: f64,
    /// Core loss `(a, b, c)` of P = a·B^b·f^c (mW/cm³, T, kHz).
    loss: (f64, f64, f64),
    /// DC bias `(b, c)` of %μ = 1/(0.01 + b·H^c) (H in Oe).
    bias: (f64, f64),
    /// Highest frequency in kHz and flux density in T of the loss graph; it starts at 5 kHz and
    /// 0.01 T.
    graph_max: (f64, f64),
    /// Printed pages: B_sat, DC-bias fit, loss graph, loss fit.
    page: &'static str,
}

const KOOL_MU: &str = "Kool Mµ (FeSiAl)";
const KOOL_MU_MAX: &str = "Kool Mµ MAX (FeSiAl)";
const HIGH_FLUX: &str = "High Flux (FeNi)";
const XFLUX: &str = "XFlux (FeSi)";

#[rustfmt::skip]
const POWDERS: [Powder; 12] = [
    Powder { id: "magnetics-kool-mu-26", name: KOOL_MU, shapes: "toroids", mu: 26.0, b_sat: 1.0,
        loss: (52.36, 1.988, 1.541), bias: (5.266e-7, 1.819), graph_max: (300.0, 0.5), page: "10, 63, 67, 109" },
    Powder { id: "magnetics-kool-mu-60", name: KOOL_MU, shapes: "toroids", mu: 60.0, b_sat: 1.0,
        loss: (44.30, 1.988, 1.541), bias: (2.142e-6, 1.855), graph_max: (300.0, 0.5), page: "10, 63, 67, 109" },
    Powder { id: "magnetics-kool-mu-max-26", name: KOOL_MU_MAX, shapes: "toroids", mu: 26.0, b_sat: 1.0,
        loss: (113.53, 2.072, 1.379), bias: (3.444e-8, 2.205), graph_max: (2000.0, 0.5), page: "10, 63, 68, 109" },
    Powder { id: "magnetics-kool-mu-max-60", name: KOOL_MU_MAX, shapes: "toroids", mu: 60.0, b_sat: 1.0,
        loss: (113.53, 2.072, 1.379), bias: (5.917e-7, 2.000), graph_max: (2000.0, 0.5), page: "10, 63, 68, 109" },
    Powder { id: "magnetics-high-flux-26", name: HIGH_FLUX, shapes: "toroids", mu: 26.0, b_sat: 1.5,
        loss: (492.31, 2.218, 1.240), bias: (4.205e-9, 2.426), graph_max: (2000.0, 0.5), page: "10, 63, 75, 109" },
    Powder { id: "magnetics-high-flux-60", name: HIGH_FLUX, shapes: "toroids", mu: 60.0, b_sat: 1.5,
        loss: (246.54, 2.218, 1.311), bias: (6.413e-8, 2.291), graph_max: (300.0, 0.5), page: "10, 63, 76, 109" },
    Powder { id: "magnetics-xflux-26", name: XFLUX, shapes: "toroids", mu: 26.0, b_sat: 1.6,
        loss: (581.54, 2.015, 1.194), bias: (6.304e-10, 2.714), graph_max: (2000.0, 0.5), page: "10, 63, 71, 109" },
    Powder { id: "magnetics-xflux-60", name: XFLUX, shapes: "toroids", mu: 60.0, b_sat: 1.6,
        loss: (557.31, 2.015, 1.194), bias: (1.489e-8, 2.613), graph_max: (2000.0, 0.5), page: "10, 63, 72, 109" },
    Powder { id: "magnetics-kool-mu-e-26", name: KOOL_MU, shapes: "E, U and EER cores", mu: 26.0, b_sat: 1.0,
        loss: (32.22, 1.988, 1.541), bias: (2.500e-7, 2.000), graph_max: (2000.0, 0.5), page: "10, 63, 86, 110" },
    Powder { id: "magnetics-kool-mu-e-60", name: KOOL_MU, shapes: "E, U and EER cores", mu: 60.0, b_sat: 1.0,
        loss: (40.27, 1.988, 1.541), bias: (3.371e-6, 1.736), graph_max: (2000.0, 0.5), page: "10, 63, 87, 110" },
    Powder { id: "magnetics-xflux-e-26", name: XFLUX, shapes: "E, U and EER cores", mu: 26.0, b_sat: 1.6,
        loss: (290.77, 2.015, 1.194), bias: (1.163e-8, 2.258), graph_max: (300.0, 1.0), page: "10, 64, 92, 110" },
    Powder { id: "magnetics-xflux-e-60", name: XFLUX, shapes: "E, U and EER cores", mu: 60.0, b_sat: 1.6,
        loss: (436.16, 2.015, 1.194), bias: (8.129e-8, 2.269), graph_max: (300.0, 0.5), page: "10, 64, 93, 110" },
];

impl Powder {
    fn record(&self) -> MagneticMaterial {
        let (a, b, c) = self.loss;
        let (b_h, c_h) = self.bias;
        MagneticMaterial {
            id: self.id.into(),
            description: format!(
                "Magnetics {}, {} µ, for {}; the catalogue states no temperature for B_sat and \
                 the core loss, 25 °C assumed",
                self.name, self.mu, self.shapes
            ),
            material_type: "powder".into(),
            steinmetz: SteinmetzParams {
                // mW/cm³ = 10³ W/m³; f in kHz = 10⁻³·f in Hz.
                k: a * 1e3 * 1e-3_f64.powf(c),
                alpha: c,
                beta: b,
            },
            fit_range: SteinmetzFitRange {
                f_min: 5e3,
                f_max: self.graph_max.0 * 1e3,
                b_peak_min: 0.01,
                b_peak_max: self.graph_max.1,
                t_core: 25.0,
            },
            mu_r: Some(self.mu),
            b_sat: vec![BsatPoint {
                t: 25.0,
                b_sat: self.b_sat,
            }],
            mu_bias: Some(PermeabilityBias::Rolloff {
                h_half: (0.01 / b_h).powf(1.0 / c_h) * OERSTED,
                exponent: c_h,
            }),
            steinmetz_t: None,
            bias_loss: None,
            source: powder_catalog(self.page),
        }
    }
}

/// Ferrite R. μ_i = 2300 ± 25 % and B = 470 mT at 25 °C from the text of p. 5; B_sat above that
/// read from its graph "Flux density vs. temperature" (1194 A/m).
fn ferrite_r() -> MagneticMaterial {
    MagneticMaterial {
        id: "magnetics-ferrite-r".into(),
        description: "Magnetics R, MnZn power ferrite, 2300 µ; Steinmetz fit to the catalogue's \
                      loss lines of 25 to 200 kHz at 100 °C, B_sat above 25 °C read from the graph"
            .into(),
        material_type: "MnZn ferrite".into(),
        steinmetz: SteinmetzParams {
            k: 2.346,
            alpha: 1.426,
            beta: 2.695,
        },
        fit_range: SteinmetzFitRange {
            f_min: 25e3,
            f_max: 200e3,
            b_peak_min: 0.035,
            b_peak_max: 0.3,
            t_core: 100.0,
        },
        mu_r: Some(2300.0),
        b_sat: [(25.0, 0.470), (60.0, 0.436), (100.0, 0.369), (120.0, 0.331)]
            .map(|(t, b_sat)| BsatPoint { t, b_sat })
            .to_vec(),
        mu_bias: None,
        steinmetz_t: Some(SteinmetzTemperature {
            ct0: 1.966,
            ct1: 0.02172,
            ct2: 1.206e-4,
        }),
        bias_loss: None,
        source: ferrite_catalog("3, 5"),
    }
}

pub(crate) fn materials() -> Vec<MagneticMaterial> {
    let mut v: Vec<_> = POWDERS.iter().map(Powder::record).collect();
    v.push(ferrite_r());
    v
}

/// Powder toroid, wound to a winding factor of 40 %: window, mean length per turn and surface are
/// catalogue values for that; h_w is the inner circumference of the coated core, π·ID.
struct Toroid {
    /// Nominal size of the bare core, OD × ID × height in mm.
    size: [f64; 3],
    /// Inner diameter of the coated core in mm (limit).
    id_coated: f64,
    /// Part numbers of the Kool Mµ core (26µ, 60µ); other materials differ in the first digits.
    parts: &'static str,
    /// mm², mm, mm³.
    a_e: f64,
    l_e: f64,
    v_e: f64,
    /// Window area in mm², turn length in mm and surface in mm² (40 % winding factor).
    a_w: f64,
    mlt: f64,
    surface: f64,
    page: &'static str,
}

#[rustfmt::skip]
const TOROIDS: [Toroid; 7] = [
    Toroid { size: [26.92, 14.73, 11.18], id_coated: 14.10, parts: "0077932A7, 0077894A7",
        a_e: 65.4, l_e: 63.5, v_e: 4150.0, a_w: 156.0, mlt: 44.6, surface: 3500.0, page: "172" },
    Toroid { size: [39.88, 24.13, 14.48], id_coated: 23.32, parts: "0077256A7, 0077083A7",
        a_e: 107.0, l_e: 98.4, v_e: 10_600.0, a_w: 427.0, mlt: 60.2, surface: 7300.0, page: "176" },
    Toroid { size: [46.74, 24.13, 18.03], id_coated: 23.32, parts: "0077440A7, 0077439A7",
        a_e: 199.0, l_e: 107.0, v_e: 21_300.0, a_w: 427.0, mlt: 74.1, surface: 9600.0, page: "180" },
    Toroid { size: [61.98, 32.59, 24.99], id_coated: 31.70, parts: "0077615A7, 0077617A7",
        a_e: 360.0, l_e: 144.0, v_e: 51_800.0, a_w: 789.0, mlt: 99.5, surface: 21_000.0, page: "187" },
    Toroid { size: [101.60, 57.15, 16.51], id_coated: 55.75, parts: "0077102A7, 0077099A7",
        a_e: 358.0, l_e: 243.0, v_e: 86_900.0, a_w: 2470.0, mlt: 111.0, surface: 36_000.0, page: "193" },
    Toroid { size: [132.56, 78.59, 25.40], id_coated: 77.19, parts: "0077337A7, 0077339A7",
        a_e: 678.0, l_e: 324.0, v_e: 220_000.0, a_w: 4710.0, mlt: 150.0, surface: 65_000.0, page: "194" },
    Toroid { size: [165.10, 102.41, 31.75], id_coated: 101.02, parts: "0077165A7 (26µ only)",
        a_e: 987.0, l_e: 412.0, v_e: 407_000.0, a_w: 8030.0, mlt: 184.0, surface: 102_000.0, page: "195" },
];

/// 77.80 × 39.34 × 25.86 mm. The catalogue (p. 192) prints V_e = 81 500 mm³, which is not A_e·l_e;
/// the datasheet of the part has 87 200 mm³ = 492 mm² · 177.2 mm and is the source here.
const TOROID_78: Toroid = Toroid {
    size: [77.80, 39.34, 25.86],
    id_coated: 38.33,
    parts: "0077775A7, 0077777A7",
    a_e: 492.0,
    l_e: 177.2,
    v_e: 87_200.0,
    a_w: 1150.0,
    mlt: 114.0,
    surface: 25_000.0,
    page: "1",
};

impl Toroid {
    fn record(&self, source: Source) -> MagneticCore {
        let [od, id, ht] = self.size;
        MagneticCore {
            id: format!("magnetics-toroid-{od:.0}x{id:.0}x{ht:.0}"),
            description: format!(
                "Magnetics powder toroid {od} x {id} x {ht} mm (Kool Mµ {}); turn length and \
                 surface for a winding factor of 40 %",
                self.parts
            ),
            shape: "toroid".into(),
            geometry: CoreGeometry {
                a_e: self.a_e * 1e-6,
                l_e: self.l_e * 1e-3,
                v_e: self.v_e * 1e-9,
                a_w: self.a_w * 1e-6,
                h_w: std::f64::consts::PI * self.id_coated * 1e-3,
                mlt: self.mlt * 1e-3,
                a_surface: self.surface * 1e-6,
            },
            source,
        }
    }
}

/// Surface in m² of the box a × b × c (mm) around the wound component.
fn box_surface(a: f64, b: f64, c: f64) -> f64 {
    2.0 * (a * b + b * c + c * a) * 1e-6
}

/// Pair of E cores with a bobbin. Window and mean length per turn are those of the bobbin (powder
/// core catalogue p. 203); h_w = 2·D is the window height of the core. The surface is derived: the
/// box around the pair, A × 2·B × (C + 2·M), with the coil filling the window width M.
struct ECore {
    id: &'static str,
    name: &'static str,
    /// Dimensions A, B, C, D, M of the half in mm.
    dim: [f64; 5],
    a_e: f64,
    l_e: f64,
    v_e: f64,
    /// Winding area in mm² and length per turn in mm of the bobbin.
    bobbin: (f64, f64),
    /// What else the user must know.
    note: &'static str,
}

/// The powder E cores have a higher inductance than μ0·μ_r·N²·A_e/l_e (their catalogue A_L).
#[rustfmt::skip]
const POWDER_E: [ECore; 4] = [
    ECore { id: "magnetics-e-5528-powder", name: "00_5528E (DIN 55/21), bobbin 00B5528B1", dim: [54.86, 27.56, 20.62, 18.52, 10.29],
        a_e: 350.0, l_e: 123.0, v_e: 43_100.0, bobbin: (302.0, 107.3),
        note: "at 26µ A_L is 116 nH, the calculation from A_e and l_e gives 93 nH" },
    ECore { id: "magnetics-e-6527-powder", name: "00_6527E (E65), bobbin 00B652701", dim: [65.15, 32.51, 27.00, 22.20, 12.09],
        a_e: 540.0, l_e: 147.0, v_e: 79_400.0, bobbin: (440.0, 168.0),
        note: "at 26µ A_L is 162 nH, the calculation from A_e and l_e gives 120 nH" },
    ECore { id: "magnetics-e-8020-powder", name: "00_8020E (E80), bobbin 00B8020B1", dim: [80.01, 38.10, 19.81, 28.02, 19.81],
        a_e: 389.0, l_e: 185.0, v_e: 72_000.0, bobbin: (896.0, 163.0),
        note: "at 26µ A_L is 103 nH, the calculation from A_e and l_e gives 69 nH" },
    ECore { id: "magnetics-e-114-powder", name: "00_114LE, bobbin OOB114LB1", dim: [114.30, 46.18, 34.93, 28.60, 22.20],
        a_e: 1220.0, l_e: 215.0, v_e: 262_000.0, bobbin: (945.0, 230.0),
        note: "at 26µ A_L is 235 nH, the calculation from A_e and l_e gives 185 nH" },
];

#[rustfmt::skip]
const FERRITE_E: [ECore; 3] = [
    ECore { id: "magnetics-e-5528-ferrite", name: "0_45528EC (E 56/28/21), bobbin 00B5528B1", dim: [55.15, 27.5, 20.6, 18.9, 10.15],
        a_e: 353.0, l_e: 124.0, v_e: 44_000.0, bobbin: (302.0, 107.3), note: "" },
    ECore { id: "magnetics-e-6527-ferrite", name: "0_46527EC (E 65/32/27), bobbin 00B652701", dim: [65.15, 32.5, 27.0, 22.4, 12.72],
        a_e: 540.0, l_e: 147.0, v_e: 79_000.0, bobbin: (440.0, 168.0), note: "" },
    ECore { id: "magnetics-e-8020-ferrite", name: "0_48020EC (E 80/38/20), bobbin 00B8020B1", dim: [80.0, 38.1, 19.8, 28.2, 19.45],
        a_e: 392.0, l_e: 184.0, v_e: 72_300.0, bobbin: (896.0, 163.0), note: "" },
];

impl ECore {
    fn record(&self, kind: &str, source: Source) -> MagneticCore {
        let [a, b, c, d, m] = self.dim;
        let note = if self.note.is_empty() {
            String::new()
        } else {
            format!("; {}", self.note)
        };
        MagneticCore {
            id: self.id.into(),
            description: format!(
                "Magnetics {kind} E core pair {}; surface derived from the dimensions{note}",
                self.name
            ),
            shape: "E".into(),
            geometry: CoreGeometry {
                a_e: self.a_e * 1e-6,
                l_e: self.l_e * 1e-3,
                v_e: self.v_e * 1e-9,
                a_w: self.bobbin.0 * 1e-6,
                h_w: 2.0 * d * 1e-3,
                mlt: self.bobbin.1 * 1e-3,
                a_surface: box_surface(a, 2.0 * b, c + 2.0 * m),
            },
            source,
        }
    }
}

/// PQ core set. The window is the area product of the catalogue divided by A_e; h_w = 2·D. The
/// mean length per turn is derived as the circle halfway between the centre post F and the window
/// diameter E, π·(E + F)/2, the surface as the box A × 2·B × E.
struct PqCore {
    size: &'static str,
    part: &'static str,
    /// Dimensions A, 2B, 2D, E, F in mm.
    dim: [f64; 5],
    a_e: f64,
    l_e: f64,
    v_e: f64,
    /// Area product W_a·A_c in cm⁴.
    area_product: f64,
}

#[rustfmt::skip]
const PQ_CORES: [PqCore; 4] = [
    PqCore { size: "32/30", part: "0_43230UG", dim: [33.0, 30.3, 21.3, 27.5, 13.5],
        a_e: 167.0, l_e: 74.7, v_e: 12_500.0, area_product: 1.66 },
    PqCore { size: "35/35", part: "0_43535UG", dim: [36.1, 34.7, 25.0, 32.0, 14.4],
        a_e: 190.0, l_e: 86.1, v_e: 16_300.0, area_product: 3.02 },
    PqCore { size: "40/40", part: "0_44040UG", dim: [41.5, 39.8, 29.5, 37.0, 14.9],
        a_e: 201.0, l_e: 102.0, v_e: 20_500.0, area_product: 4.84 },
    PqCore { size: "50/50", part: "0_45050UG", dim: [51.0, 50.0, 36.1, 44.0, 20.0],
        a_e: 328.0, l_e: 113.0, v_e: 37_100.0, area_product: 8.28 },
];

impl PqCore {
    fn record(&self) -> MagneticCore {
        let [a, b2, d2, e, f] = self.dim;
        MagneticCore {
            id: format!("magnetics-pq-{}", self.size.replace('/', "-")),
            description: format!(
                "Magnetics ferrite PQ {} core set {}; turn length and surface derived from the \
                 dimensions",
                self.size, self.part
            ),
            shape: "PQ".into(),
            geometry: CoreGeometry {
                a_e: self.a_e * 1e-6,
                l_e: self.l_e * 1e-3,
                v_e: self.v_e * 1e-9,
                // cm⁴ = 10⁻⁸ m⁴.
                a_w: self.area_product * 1e-8 / (self.a_e * 1e-6),
                h_w: d2 * 1e-3,
                mlt: std::f64::consts::PI * 0.5 * (e + f) * 1e-3,
                a_surface: box_surface(a, b2, e),
            },
            source: ferrite_catalog("59"),
        }
    }
}

pub(crate) fn cores() -> Vec<MagneticCore> {
    let mut v: Vec<_> = TOROIDS
        .iter()
        .map(|t| t.record(powder_catalog(t.page)))
        .collect();
    // Between the 62 mm and the 102 mm core.
    v.insert(
        4,
        TOROID_78.record(source(
            "0077771A7 datasheet",
            "12/5/2024",
            TOROID_78.page,
            "Datasheets/0077771A7.pdf",
        )),
    );
    v.extend(
        POWDER_E
            .iter()
            .map(|e| e.record("powder", powder_catalog("197, 198, 203"))),
    );
    v.extend(FERRITE_E.iter().map(|e| {
        e.record(
            "ferrite",
            ferrite_catalog("31; bobbin: Powder Cores Catalog 2025 p. 203"),
        )
    }));
    v.extend(PQ_CORES.iter().map(PqCore::record));
    v
}
