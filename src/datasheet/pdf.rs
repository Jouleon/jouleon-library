//! Text extraction per page from PDF bytes (feature `pdf`).
//!
//! Uses `pdf-extract` (MIT, pure Rust on top of `lopdf`). The parser works on bytes only; the
//! caller reads the file. `pdf-extract` panics on some malformed fonts, so every call is
//! wrapped in [`std::panic::catch_unwind`] and a panic becomes [`DatasheetError::Pdf`] (with
//! `panic = "abort"` builds this protection does not apply; desktop builds unwind).

use pdf_extract::{output_doc_page, Document, PlainTextOutput};

use super::DatasheetError;

/// Largest accepted PDF size in bytes (50 MB). Datasheets are a few MB at most.
pub const MAX_PDF_BYTES: usize = 50 * 1024 * 1024;

/// Extracts the text of every page of a PDF given as bytes. Element `k` of the result is the
/// text of page `k + 1` (lines separated by `\n`; Ω and µ look-alikes normalised to U+03A9
/// and U+00B5). A page whose text cannot be extracted is
/// returned as an empty string, so page numbers stay aligned with the document.
///
/// Encrypted documents are opened with the empty user password (the usual "no copy" protection
/// of datasheets); other passwords are not supported.
///
/// # Errors
///
/// [`DatasheetError::Pdf`] if the bytes are larger than [`MAX_PDF_BYTES`], not a PDF, cannot be
/// decrypted, have no pages or make the parser fail.
pub fn extract_pages(bytes: &[u8]) -> Result<Vec<String>, DatasheetError> {
    if bytes.len() > MAX_PDF_BYTES {
        return Err(DatasheetError::Pdf(format!(
            "file is larger than {MAX_PDF_BYTES} bytes"
        )));
    }
    let result = std::panic::catch_unwind(|| extract_pages_inner(bytes));
    match result {
        Ok(r) => r,
        Err(_) => Err(DatasheetError::Pdf(
            "the PDF parser failed on this document (unsupported or damaged font or structure)"
                .into(),
        )),
    }
}

fn extract_pages_inner(bytes: &[u8]) -> Result<Vec<String>, DatasheetError> {
    let mut doc = Document::load_mem(bytes)
        .map_err(|e| DatasheetError::Pdf(format!("not a readable PDF: {e}")))?;
    if doc.is_encrypted() {
        doc.decrypt("")
            .map_err(|e| DatasheetError::Pdf(format!("encrypted PDF cannot be opened: {e}")))?;
    }
    let n = doc.get_pages().len();
    if n == 0 {
        return Err(DatasheetError::Pdf("the PDF has no pages".into()));
    }
    let mut pages = Vec::with_capacity(n);
    for page in 1..=n as u32 {
        let mut text = String::new();
        let ok = {
            let mut out = PlainTextOutput::new(&mut text);
            output_doc_page(&doc, &mut out, page).is_ok()
        };
        pages.push(if ok { normalise(&text) } else { String::new() });
    }
    Ok(pages)
}

/// Maps look-alike code points that PDF glyph names produce to the ones used in units:
/// OHM SIGN (U+2126, glyph "Omega") → GREEK CAPITAL OMEGA (U+03A9), GREEK SMALL MU (U+03BC)
/// → MICRO SIGN (U+00B5).
fn normalise(text: &str) -> String {
    text.replace('\u{2126}', "\u{3a9}")
        .replace('\u{3bc}', "\u{b5}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datasheet::fixture::example_mosfet_650v_pdf;

    #[test]
    fn fixture_pdf_pages_are_extracted() {
        let pages = extract_pages(&example_mosfet_650v_pdf()).unwrap();
        assert_eq!(pages.len(), 3);
        // Subscripts are joined to their symbol and the Symbol-font Ω comes through.
        assert!(pages[1].contains("RDS(on) VGS = 10 V, ID = 15 A, Tj = 25 °C – 45 60 mΩ"));
        assert!(pages[2].contains("Eon VDS = 400 V"));
        assert!(pages[0].contains("FIXTURE"));
        // The generated fixture stays small (< 50 kB).
        assert!(example_mosfet_650v_pdf().len() < 50_000);
    }

    #[test]
    fn broken_input_is_an_error_not_a_panic() {
        assert!(matches!(
            extract_pages(b"not a pdf"),
            Err(DatasheetError::Pdf(_))
        ));
        assert!(matches!(extract_pages(b""), Err(DatasheetError::Pdf(_))));
        let pdf = example_mosfet_650v_pdf();
        // Truncated and corrupted documents must not panic (error or partial text is fine).
        for cut in [10, pdf.len() / 3, pdf.len() / 2, pdf.len() - 30] {
            let _ = extract_pages(&pdf[..cut]);
        }
        let mut bad = pdf.clone();
        for b in bad.iter_mut().skip(200).step_by(7) {
            *b = b'#';
        }
        let _ = extract_pages(&bad);
    }
}
