//! Real magnetic materials and cores of the built-in library against other places of the same
//! catalogues: the records come from the fit formulas and the dimension tables, the expected values
//! from the graphs (end points of the printed lines), the comparison table and the A_L tables.

use jouleon_core::losses::{CoreGeometry, PermeabilityBias};
use jouleon_library::{
    builtin_magnetic_cores, builtin_magnetic_materials, find_magnetic_core, find_magnetic_material,
    ExtractedBy, MagneticMaterial,
};

const OERSTED: f64 = 1e3 / (4.0 * std::f64::consts::PI);
const MU_0: f64 = 4e-7 * std::f64::consts::PI;

fn material(id: &str) -> MagneticMaterial {
    find_magnetic_material(id).unwrap_or_else(|| panic!("{id}"))
}

fn close(got: f64, want: f64, tol: f64, what: &str) {
    assert!((got / want - 1.0).abs() <= tol, "{what}: {got} for {want}");
}

/// Core loss in mW/cm³ at f in kHz and B in T.
fn loss(m: &MagneticMaterial, f: f64, b: f64) -> f64 {
    m.steinmetz_params().unwrap().p_v_sine(f * 1e3, b).unwrap() / 1e3
}

/// Permeability under a bias of `h` in Oe over the initial one.
fn ratio(m: &MagneticMaterial, h: f64) -> f64 {
    match m.mu_bias.as_ref().unwrap() {
        PermeabilityBias::Rolloff { h_half, exponent } => {
            1.0 / (1.0 + (h * OERSTED / h_half).powf(*exponent))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn real_records_are_valid_and_checked_by_a_person() {
    let materials = builtin_magnetic_materials();
    let cores = builtin_magnetic_cores();
    let real = materials
        .iter()
        .filter(|m| !m.is_example())
        .map(|m| (&m.id, &m.source))
        .chain(
            cores
                .iter()
                .filter(|c| !c.is_example())
                .map(|c| (&c.id, &c.source)),
        );
    let mut n = 0;
    for (id, source) in real {
        n += 1;
        assert!(id.starts_with("magnetics-"), "{id}");
        match &source.datasheet().unwrap().extracted_by {
            ExtractedBy::AiImport { reviewer } => assert!(!reviewer.contains("pending")),
            ExtractedBy::Manual { by } => assert!(!by.is_empty()),
        }
    }
    assert_eq!(n, 13 + 19);
    // The example records stay first: the designer starts with them.
    assert!(materials[0].is_example() && cores[0].is_example());
}

/// Powder core catalogue p. 10, "Core Loss - 60µ" at 1000 G and "Perm vs. DC Bias - 60µ".
#[test]
fn comparison_table_of_the_60u_toroids() {
    for (id, p_50k, p_100k, h_80, h_50) in [
        ("magnetics-kool-mu-60", 215.0, 550.0, 45.0, 95.0),
        ("magnetics-kool-mu-max-60", 210.0, 550.0, 65.0, 130.0),
        ("magnetics-xflux-60", 575.0, 1280.0, 100.0, 170.0),
        ("magnetics-high-flux-60", 250.0, 625.0, 100.0, 185.0),
    ] {
        let m = material(id);
        close(loss(&m, 50.0, 0.1), p_50k, 0.13, id);
        close(loss(&m, 100.0, 0.1), p_100k, 0.05, id);
        assert!(
            (ratio(&m, h_80) - 0.8).abs() < 0.015,
            "{id} {}",
            ratio(&m, h_80)
        );
        assert!(
            (ratio(&m, h_50) - 0.5).abs() < 0.03,
            "{id} {}",
            ratio(&m, h_50)
        );
    }
}

/// End point of the 100 kHz line in each loss graph (p. 67 to 93): flux density in T for the
/// upper edge of the graph; and the field in Oe where the bias curve leaves its graph at 30 %
/// (p. 48 to 55). Read from the vector drawing of the file.
#[test]
fn graphs_of_all_powder_materials() {
    for (id, p, b, h_30) in [
        ("magnetics-kool-mu-26", 1980.0, 0.1727, 361.0),
        ("magnetics-kool-mu-60", 1990.0, 0.1901, 150.5),
        ("magnetics-kool-mu-max-26", 1978.0, 0.1853, 438.0),
        ("magnetics-kool-mu-max-60", 1978.0, 0.1853, 197.0),
        ("magnetics-high-flux-26", 1981.0, 0.1427, 600.9),
        ("magnetics-high-flux-60", 1979.0, 0.1680, 265.1),
        ("magnetics-xflux-26", 1991.0, 0.1192, 614.3),
        ("magnetics-xflux-60", 1988.0, 0.1218, 235.2),
        ("magnetics-kool-mu-e-26", 1990.0, 0.2243, 306.1),
        ("magnetics-kool-mu-e-60", 1985.0, 0.1987, 160.9),
        ("magnetics-xflux-e-26", 9900.0, 0.3770, 622.0),
        ("magnetics-xflux-e-60", 1982.0, 0.1395, 254.9),
    ] {
        let m = material(id);
        close(loss(&m, 100.0, b), p, 0.03, id);
        assert!(
            (ratio(&m, h_30) - 0.3).abs() < 0.006,
            "{id} {}",
            ratio(&m, h_30)
        );
    }
}

/// Ferrite catalogue p. 3 (typical losses of R, sine wave) and p. 5 (end points of the lines).
#[test]
fn ferrite_r_against_table_and_graph() {
    let m = material("magnetics-ferrite-r");
    close(loss(&m, 25.0, 0.2), 60.0, 0.10, "25 kHz, 200 mT");
    close(loss(&m, 100.0, 0.1), 58.0, 0.11, "100 kHz, 100 mT");
    close(loss(&m, 25.0, 0.2994), 175.3, 0.08, "25 kHz line");
    close(loss(&m, 100.0, 0.2994), 1151.5, 0.08, "100 kHz line");
    close(loss(&m, 200.0, 0.2465), 2046.0, 0.08, "200 kHz line");
    // Table values over that at 100 °C, both rows.
    let c = |t: f64| {
        let k = m.steinmetz_t.unwrap();
        k.ct0 - k.ct1 * t + k.ct2 * t * t
    };
    for (t, at_25k, at_100k) in [(25.0, 90.0, 87.0), (60.0, 65.0, 64.0), (120.0, 65.0, 64.0)] {
        close(c(t), at_25k / 60.0, 0.02, "25 kHz, 200 mT");
        close(c(t), at_100k / 58.0, 0.02, "100 kHz, 100 mT");
    }
    close(c(100.0), 1.0, 1e-9, "fit temperature");
}

/// A_L of the powder toroids (p. 172 to 195) in nH: μ0·μ_r·A_e/l_e within its tolerance of 8 %;
/// and the effective parameters of IEC 60205 from the dimensions (the catalogue rounds the edges).
#[test]
fn toroids_agree_with_a_l_and_dimensions() {
    for (id, size, a_l_26) in [
        ("magnetics-toroid-27x15x11", [26.92, 14.73, 11.18], 32.0),
        ("magnetics-toroid-40x24x14", [39.88, 24.13, 14.48], 35.0),
        ("magnetics-toroid-47x24x18", [46.74, 24.13, 18.03], 59.0),
        ("magnetics-toroid-62x33x25", [61.98, 32.59, 24.99], 82.0),
        ("magnetics-toroid-78x39x26", [77.80, 39.34, 25.86], 88.0),
        ("magnetics-toroid-102x57x17", [101.60, 57.15, 16.51], 48.0),
        ("magnetics-toroid-133x79x25", [132.56, 78.59, 25.40], 68.0),
        ("magnetics-toroid-165x102x32", [165.10, 102.41, 31.75], 78.0),
    ] {
        let core = find_magnetic_core(id).unwrap_or_else(|| panic!("{id}"));
        assert!(!core.fringing_by_default());
        let g = core.geometry;
        close(MU_0 * 26.0 * g.a_e / g.l_e * 1e9, a_l_26, 0.08, id);
        let [od, inner, ht] = size.map(|x| x * 1e-3);
        let t = CoreGeometry::toroid(od, inner, ht).unwrap();
        close(g.a_e, t.a_e, 0.06, id);
        close(g.l_e, t.l_e, 0.035, id);
    }
}

/// V_e = l_e·A_e for every core, and the windings fit: a turn is longer than the way around a
/// circle of the area A_e, the surface larger than that of a cube of the volume V_e.
#[test]
fn cores_are_consistent() {
    for c in builtin_magnetic_cores().iter().filter(|c| !c.is_example()) {
        let g = c.geometry;
        close(g.v_e, g.a_e * g.l_e, 0.02, &c.id);
        assert!(
            g.mlt > 2.0 * (std::f64::consts::PI * g.a_e).sqrt(),
            "{}",
            c.id
        );
        assert!(g.a_surface > 6.0 * g.v_e.powf(2.0 / 3.0), "{}", c.id);
    }
}
