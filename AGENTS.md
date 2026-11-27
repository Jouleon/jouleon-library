# jouleon-library – agent notes

Owner role: `library-io` · Full instructions: [docs/agents/implementation/library-io.md](../../docs/agents/implementation/library-io.md)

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
- `from_json` / `to_json` (`src/file.rs`): library file with `format_version` (currently 1).
  A part without `source` is `LibraryError::MissingSource`. Shape changes bump the version and
  add a migration test against a stored file in `tests/data/`.

Repository-wide rules: [AGENTS.md](../../AGENTS.md).
