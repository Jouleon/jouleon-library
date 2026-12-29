# jouleon-library – agent notes

Owner role: `library-io` · Full instructions: [docs/agents/implementation/library-io.md](https://github.com/jouleon/jouleon/blob/main/docs/agents/implementation/library-io.md)

- Component data mapped to `jouleon-core` parameter structs. No physics, no interpolation here.
- Never invent datasheet values for real part numbers. Every record has a source; example parts are `example-*`.
- Curves are stored as sampled tables with units and test conditions.

## Provenance model (P1-LIB-01)

- `Switch::source: Source` is required (no serde default). `Source::Datasheet(DatasheetRef)` names
  title, manufacturer, optional document number, revision, page/figure and `extracted_by`
  (`manual` or `ai_import` with a reviewer). `Source::Example` marks generic example parts.
- `Switch::validate` / `validate_all`: `example-*` ids (case-insensitive) must use
  `Source::Example` and say "example" in the description; `Source::Example` requires an
  `example-*` id; datasheet fields must not be blank; ids are unique.
- `from_json` / `to_json` (`src/file.rs`): library file with `format_version` (currently 5,
  see below and the version list in `src/file.rs`). A part without `source` is `LibraryError::MissingSource`. Shape changes bump the
  version and add a migration test against a stored file in `tests/data/`.

## IGBT records (P1-LIB-02)

- `IgbtRecord` (`src/igbt.rs`): one switch position (IGBT + antiparallel diode) of a module or
  discrete. Same provenance rules as `Switch` (shared `validate_provenance`), plus range checks
  (`LibraryError::InvalidValue`). Mapping in the same module: `igbt_params()`,
  `diode_params()`, `e_on_table()`, `e_off_table()`, `e_rec_table()`.
- Temperature convention (decided by Lukas): threshold voltage absolute in V/K, slope
  resistance relative in 1/K, exactly as `jouleon_core::losses::{IgbtParams, DiodeParams}`.
- Switching data (`switching`, `recovery`, tables, gate resistances) is optional. Missing data
  stays `None` and the mapping returns `LibraryError::MissingValue`; never fill it with a guess.
- Built-ins: `builtin_igbts()` / `find_igbt()`. `example-igbt-1200v` carries the inline device
  of `tests/reference/topology/b6-spwm-igbt` (tested against `case.json`); keep them in sync.
- File format 2 adds the optional top-level list `igbts`; v1 files load with no IGBTs (an
  `igbts` key in a v1 file is ignored). `read_library` / `write_library` handle all device
  classes; ids are unique across classes. A record in `igbts` without source is
  `LibraryError::MissingSourceInList`.

## Magnetic materials (P5-IO-02)

- `MagneticMaterial` (`src/magnetics.rs`): Steinmetz parameters (SI: k in W/m³ with f in Hz,
  B̂ in T) with the fit range (f, B̂, core temperature) and the same provenance rules as
  `Switch`. Mapping: `steinmetz_params()`. Built-ins: `builtin_magnetic_materials()` /
  `find_magnetic_material()`; generic `example-*` (illustrative values) first, then the real
  materials and cores of Magnetics (`src/magnetics_parts.rs`: catalogue numbers in the printed
  units, converted in code; checks against graphs and tables in `tests/magnetics_parts.rs`).
  Built in only: users cannot store their own in a library file yet (needs a file version bump).
- Designer data (V20-CORE-02): optional `mu_r` and `b_sat` (B_sat(T) table) on
  `MagneticMaterial` (serde default, older records parse); `design_material()` maps to
  `jouleon_core::losses::DesignMaterial` and returns `MissingValue` when they are absent.
  `MagneticCore` (`CoreGeometry` + provenance), `builtin_magnetic_cores()` /
  `find_magnetic_core()`: the examples `example-toroid` (equal to
  `CoreGeometry::toroid(27, 14, 11 mm)`, tested) and `example-ee-core`, then the real cores.

## Record files and semantic merge (Git support G1/G2, jouleon/jouleon#352, #353)

- Library format 4 added the record file (`write_record` / `read_record`): one record per file
  (`library/parts/<id>.json` of a Git workspace, name from `record_file_name`),
  `{"format_version": 5, "kind": "mosfet" | "igbt", ...}`. Canonical: same record, same
  bytes; one changed value, one changed line (`tests/record_files.rs`, stored files in
  `tests/data/record_v4_*.json`). `library_record_files` / `library_from_record_files` split and
  join a whole library.
- `merge` (`src/merge.rs`): JSON diff and three-way merge by meaning (objects by key, arrays of
  objects by `id`/`name`/`part`, everything else as one value). Used by `jouleon-io` for project
  files and by `jouleon-vcs`. Never computes a value; property tests in `tests/merge_props.rs`.

## EMC filter design (jouleon/jouleon#443, #447)

- `ChokeMaterial` (`src/emc.rs`): complex permeability over the frequency and B_sat(T) of the core of
  a common-mode choke. `DetailedIgbt`: IGBT with real switching edges, as `DetailedMosfet` for a
  MOSFET. Same provenance rules as `Switch`.
- Built in only, not part of the library file, and generic `example-*` records so far. A real
  material needs a published µ' and µ'' curve; Magnetics publishes only µ'.

## Thyristors (jouleon/jouleon#426)

- `ThyristorRecord` (`src/thyristor.rs`): on-state line, t_q, thermal model. Built in only, not part of the library file,
  and generic `example-*` records so far. The conduction loss uses `DiodeParams` with a recovery energy of 0.

## Limits of the conducted emission (jouleon/jouleon#436)

- `EmissionLimit` (`src/limits.rs`): quasi-peak and average `LimitLine` (dBµV over Hz), inductance of
  the artificial network it belongs to, note and source. Built in: CISPR 11 group 1 and
  47 CFR 15.107, classes A and B. Levels and margins are calculated in `jouleon_core::emc`.
- `RadiatedLimit` (`src/radiated_limits.rs`, jouleon/jouleon#453): field strength in dBµV/m at one antenna distance
  and kind of site; never convert it to another distance.
- `HarmonicLimit` (`src/harmonic_limits.rs`, jouleon/jouleon#449): harmonic currents at the mains, classes A
  to D of IEC 61000-3-2 and two tables of IEC 61000-3-12. Evaluated by `jouleon_core::mains`.
- A new limit needs a source with section or page. No text may say that equipment passes.

Repository-wide rules: [AGENTS.md](https://github.com/jouleon/jouleon/blob/main/AGENTS.md).
