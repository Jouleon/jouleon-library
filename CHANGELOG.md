# Changelog

All notable changes to `jouleon-library` are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [6.0.1] - 2027-01-02

### Changed

- Pin jouleon-core 6.0.1.

## [6.0.0] - 2027-01-02

### Changed

- **Breaking:** pin jouleon-core 6.0.0, whose types are part of the public API.

## [5.0.2] - 2026-12-31

### Changed

- Pin jouleon-core 5.1.0.

## [5.0.1] - 2026-12-30

### Changed

- Pin jouleon-core 5.0.1: faster circuit simulation, same results.

## [5.0.0] - 2026-12-29

### Breaking

- `Switch::electrical` has the block `freewheel` of jouleon-core 5.0.0, `DiodeChip` the field `recovery_free` and
  `datasheet::ConfirmInput` the field `freewheel`. Library format 6; older files are read
  without a statement and give the same losses as before.

### Added

- Parts state the freewheeling device their E_on was measured with (jouleon/jouleon#466): the body diode of the same part
  for G3R40MT12K, G3F25MT06K and the silicon and SiC examples, a HEMT for `example-gan-650v`, which conducts in
  reverse without a stored charge. `example-sic-1200v` has a second E_on for a diode without recovery.
- A diode can state that it has no reverse recovery (SiC Schottky): `DiodeChip::recovery_free`. New example
  `example-igbt-sic-diode-1200v`.

### Changed

- Pin jouleon-core 5.0.0.

## [4.0.0] - 2026-12-29

### Breaking

- `Switch::electrical` has the temperature coefficients of the switching energies `e_on_tc` and `e_off_tc` of jouleon-core
  4.0.0. Library format 5; files of version 1 to 4 are read with coefficients of 0.

### Added

- G3R40MT12K and G3F25MT06K: E_on and E_off over the temperature, from Fig. 25 and Fig. 27 of the datasheets.
  The coefficients are relative and apply to the energies of the data table. For G3F25MT06K the table has lower energies at
  25 °C (46 and 23 µJ) than the figure (about 52 and 35 µJ), so the absolute slope is smaller than in the figure as well.

### Changed

- Pin jouleon-core 4.0.0.

## [3.9.0] - 2026-12-29

### Added

- `ThyristorRecord` with `builtin_thyristors` and `find_thyristor` (jouleon/jouleon#426): on-state characteristic, turn-off
  time t_q and thermal model of a phase control thyristor, mapped to the conduction parameters of jouleon-core. Two
  generic `example-*` parts, built in only.

### Changed

- Pin jouleon-core 3.15.0.

## [3.8.4] - 2026-12-29

### Changed

- Pin jouleon-core 3.14.0.

## [3.8.3] - 2026-12-29

### Changed

- Pin jouleon-core 3.13.1.

## [3.8.2] - 2026-12-28

### Changed

- Pin jouleon-core 3.13.0.

## [3.8.1] - 2026-12-28

### Changed

- Pin jouleon-core 3.12.0.

## [3.8.0] - 2026-12-28

### Added

- Limits of the radiated emission (module `radiated_limits`, jouleon/jouleon#453): `RadiatedLimit`
  with a quasi-peak and an average line in dBµV/m, the antenna distance and the kind of site it belongs
  to, note and source. Built in: UN Regulation No. 10 (1 m), CISPR 11 (EN 55011) group 1 classes A and B (3 m, 10 m) and
  47 CFR 15.109 (class B at 3 m, class A at 10 m).

### Changed

- Pin jouleon-core 3.11.0 (estimate of the radiated emission).

## [3.7.0] - 2026-12-28

### Added

- Limits of the harmonic currents at the mains (module `harmonic_limits`, jouleon/jouleon#449):
  `HarmonicLimit` with table, range of the input current, note and source. Built in: classes A to D of
  IEC 61000-3-2 and two tables of IEC 61000-3-12.

### Changed

- Pin jouleon-core 3.10.0 (receiver, harmonics and power).

## [3.6.0] - 2026-12-28

### Added

- Records for EMC filters (module `emc`, jouleon/jouleon#443, #447): `ChokeMaterial` (complex
  permeability over the frequency and saturation of the core of a common-mode choke) and
  `DetailedIgbt` (datasheet values of an IGBT with its diode for real switching edges), with generic
  examples.

### Changed

- Pin jouleon-core 3.9.0 (EMC filter, real edges with transformers and IGBTs).

## [3.5.0] - 2026-12-27

### Added

- Limits of the conducted emission (module `limits`, jouleon/jouleon#436): `EmissionLimit` with a
  quasi-peak and an average line, the inductance of the artificial network it belongs to, note and
  source. Built in: CISPR 11 (EN 55011) group 1 and
  47 CFR 15.107 (FCC), each with classes A and B, 150 kHz to 30 MHz.

### Changed

- Pin jouleon-core 3.8.0 (conducted emission).

## [3.4.2] - 2026-12-27

### Changed

- Pin jouleon-core 3.7.0 (memory limit for circuit transients), so that every repository above links
  one jouleon-core. No code change.

## [3.4.1] - 2026-12-25

### Changed

- Pin jouleon-core 3.6.1 (full bridge with a large leakage inductance), so that every repository
  above links one jouleon-core. No code change.

## [3.4.0] - 2026-12-25

### Added

- Real magnetic materials (#12), read from the catalogues of Magnetics and checked by a person:
  the powders Kool Mµ, Kool Mµ MAX, High Flux and XFlux with 26µ and 60µ (toroids; Kool Mµ and
  XFlux also with the fits for E cores) and the power ferrite R. With core loss and its range,
  B_sat and, for the powders, the permeability under DC bias.
- Real cores (#12): eight powder toroids of 27 to 165 mm, four powder E cores of 55 to 114 mm,
  three ferrite E cores of 55 to 80 mm and four ferrite PQ cores of 32/30 to 50/50.
- `builtin_magnetic_materials` and `builtin_magnetic_cores` are no longer lists of examples only;
  the examples stay first. The descriptions say what is derived or assumed.

### Changed

- Pin jouleon-core 3.6.0.

## [3.3.0] - 2026-12-24

### Added

- The SiC MOSFETs `G3R40MT12K` and `G3F25MT06K` (Navitas GeneSiC) as loss records (`builtin`) and
  as records for real switching edges (`builtin_detailed_mosfets`), read from the datasheets and
  checked by a person. The descriptions say where a record does not hold. `builtin` is no longer a
  list of example parts only.

## [3.2.0] - 2026-12-24

### Added

- `DetailedMosfet`: datasheet record of a MOSFET for the detailed switching model of
  jouleon-core (channel, capacitances, body diode, package) with source, checks and mapping to
  `MosfetModel`; the built-in `example-detailed-sic-1200v` has illustrative values.

### Changed

- Pin jouleon-core 3.5.0.

## [3.1.4] - 2026-12-24

### Changed

- Pin jouleon-core 3.4.0 (detailed transient for real switching edges), so that every repository
  above links one jouleon-core. No code change.

## [3.1.3] - 2026-12-24

### Changed

- Pin jouleon-core 3.3.0 (controller design and step figures), so that every repository above
  links one jouleon-core. No code change.

## [3.1.2] - 2026-12-23

### Changed

- Pin jouleon-core 3.2.0 (sampled closed loop of the switching transient), so that every repository above links one
  jouleon-core. No code change.

## [3.1.1] - 2026-12-20

### Changed

- Pin jouleon-core 3.1.0 (jouleon/jouleon-core#4), so that every repository above links one
  jouleon-core for release v3.0.0 of Jouleon. No code change.

## [3.1.0] - 2026-12-20

### Added

- Library format 4: record files, one record per file, for the library of a Git workspace
  (`write_record`, `read_record`, `record_file_name`, `library_record_files`,
  `library_from_record_files`; Git support G1, jouleon/jouleon#352). The single library file
  keeps its shape and is written as version 4.
- Module `merge`: JSON diff and three-way merge by meaning (objects by key, arrays of objects by
  id, other values whole), with conflicts and resolutions (G2, jouleon/jouleon#353).

## [3.0.0] - 2026-12-19

### Changed

- Moved out of the Jouleon monorepo into its own repository `jouleon/jouleon-library`, with its full
  history (multi-repo split, step R3, jouleon/jouleon#322). The code equals `jouleon-library` 2.17.1
  of the monorepo (main fa8a84a); the major version marks the new way the crate is obtained (Git
  tag of this repo instead of a path in the monorepo).
