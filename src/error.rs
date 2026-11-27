//! Errors from loading and validating library data.

/// Error from loading or validating library records.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LibraryError {
    /// The input is not well-formed (syntax error, wrong type, missing required field).
    Parse(String),
    /// The library file has a format version this build cannot read.
    UnsupportedFormatVersion {
        /// Version found in the file.
        found: u64,
        /// Highest version this build reads.
        supported: u32,
    },
    /// A record has no `source`. Every record must name its datasheet or be marked as example.
    MissingSource {
        /// Position of the record in the input (0-based).
        index: usize,
        /// Id of the record, if it has one.
        id: Option<String>,
    },
    /// A part named `example-*` claims a datasheet source. Example parts carry illustrative
    /// values only and must use `Source::Example`.
    ExampleClaimsDatasheet {
        /// Part id.
        id: String,
    },
    /// A part marked `Source::Example` does not have an `example-*` id.
    ExampleNotNamedAsExample {
        /// Part id.
        id: String,
    },
    /// An example part's description does not say that it is an example.
    ExampleDescriptionMissingMarker {
        /// Part id.
        id: String,
    },
    /// A required text field is empty or only whitespace.
    EmptyField {
        /// Part id (may itself be empty when `field` is `"id"`).
        id: String,
        /// Field path, e.g. `"source.revision"`.
        field: &'static str,
    },
    /// Two records share the same id.
    DuplicateId {
        /// The duplicated id.
        id: String,
    },
    /// A record in a list other than `parts` (e.g. `igbts`) has no `source`.
    /// (`parts` reports [`LibraryError::MissingSource`].)
    MissingSourceInList {
        /// Name of the list in the library file, e.g. `"igbts"`.
        list: &'static str,
        /// Position of the record in that list (0-based).
        index: usize,
        /// Id of the record, if it has one.
        id: Option<String>,
    },
    /// A numeric value of a record is out of its valid range (e.g. negative, not finite,
    /// inconsistent table size).
    InvalidValue {
        /// Part id.
        id: String,
        /// Field path, e.g. `"igbt.on_state"`.
        field: &'static str,
        /// What is wrong, from the range check.
        message: String,
    },
    /// A value needed for a mapping is not in the record (it was left empty because the
    /// datasheet does not give it). Never filled with a guess.
    MissingValue {
        /// Part id.
        id: String,
        /// Field path, e.g. `"igbt.switching"`.
        field: &'static str,
    },
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibraryError::Parse(m) => write!(f, "library data is malformed: {m}"),
            LibraryError::UnsupportedFormatVersion { found, supported } => write!(
                f,
                "library format version {found} is not supported (this build reads up to {supported})"
            ),
            LibraryError::MissingSource { index, id } => match id {
                Some(id) => write!(f, "record {index} ({id}) has no source"),
                None => write!(f, "record {index} has no source"),
            },
            LibraryError::ExampleClaimsDatasheet { id } => write!(
                f,
                "{id}: example parts must not claim a datasheet source (use source kind \"example\")"
            ),
            LibraryError::ExampleNotNamedAsExample { id } => write!(
                f,
                "{id}: parts with source kind \"example\" must have an id starting with \"example-\""
            ),
            LibraryError::ExampleDescriptionMissingMarker { id } => write!(
                f,
                "{id}: the description of an example part must say it is an example"
            ),
            LibraryError::EmptyField { id, field } => write!(f, "{id}: field {field} is empty"),
            LibraryError::DuplicateId { id } => write!(f, "duplicate part id: {id}"),
            LibraryError::MissingSourceInList { list, index, id } => match id {
                Some(id) => write!(f, "{list} record {index} ({id}) has no source"),
                None => write!(f, "{list} record {index} has no source"),
            },
            LibraryError::InvalidValue { id, field, message } => {
                write!(f, "{id}: invalid value in {field}: {message}")
            }
            LibraryError::MissingValue { id, field } => write!(
                f,
                "{id}: {field} is not given for this part (the datasheet value is missing)"
            ),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<LibraryError> for jouleon_core::Error {
    /// Maps to [`jouleon_core::Error::InvalidParameter`] with the display text.
    fn from(e: LibraryError) -> Self {
        jouleon_core::Error::InvalidParameter(e.to_string())
    }
}
