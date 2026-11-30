//! Excerpt of the datasheet text for small model context windows.

use super::heuristic::{match_key, parse_row};

/// Lines of context kept after a matching line (continuation rows such as R_DS(on) at a
/// second temperature).
const CONTEXT_AFTER: usize = 1;

/// Number of leading non-empty lines of page 1 always kept (title, manufacturer, revision).
const HEADER_LINES: usize = 4;

/// Selects the lines of `pages` (element `k` is page `k + 1`) that contain a known key (see
/// [`super::FieldKey`]) plus the line after each and the first lines of page 1 (metadata),
/// keeping the page structure with a marker line `--- page N ---` before the lines of each page,
/// so a model can cite the page of every value.
///
/// The result has at most `max_chars` characters (Unicode scalar values): lines are added in
/// document order until the next one (with its page marker) would not fit. Whitespace inside a
/// line is collapsed.
pub fn relevant_excerpt(pages: &[String], max_chars: usize) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    'pages: for (p, text) in pages.iter().enumerate() {
        let lines: Vec<String> = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty())
            .collect();
        let mut keep = vec![false; lines.len()];
        for (i, l) in lines.iter().enumerate() {
            if p == 0 && i < HEADER_LINES {
                keep[i] = true;
            }
            if match_key(&parse_row(l).label).is_some() {
                for k in keep.iter_mut().skip(i).take(CONTEXT_AFTER + 1) {
                    *k = true;
                }
            }
        }
        let mut marker = Some(format!("--- page {} ---\n", p + 1));
        for (l, _) in lines.iter().zip(&keep).filter(|(_, k)| **k) {
            let marker_len = marker.as_ref().map_or(0, |m| m.chars().count());
            let need = marker_len + l.chars().count() + 1;
            if used + need > max_chars {
                break 'pages;
            }
            if let Some(m) = marker.take() {
                out.push_str(&m);
            }
            out.push_str(l);
            out.push('\n');
            used += need;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<String> {
        vec![
            "FIXTURE title line\nsome text\n\nmore\nother\nunrelated line\nDrain-source voltage VDS 650 V\n".into(),
            "nothing here\n".into(),
            "intro\nTurn-on energy Eon VDS = 400 V 120 µJ\nnext line\nfar away\n".into(),
        ]
    }

    #[test]
    fn keeps_key_lines_with_page_markers() {
        let e = relevant_excerpt(&pages(), 10_000);
        assert_eq!(
            e,
            "--- page 1 ---\nFIXTURE title line\nsome text\nmore\nother\nDrain-source voltage VDS 650 V\n\
             --- page 3 ---\nTurn-on energy Eon VDS = 400 V 120 µJ\nnext line\n"
        );
    }

    #[test]
    fn respects_the_character_budget() {
        let full = relevant_excerpt(&pages(), 10_000);
        for max in [0, 10, 20, 40, 80, 120] {
            let e = relevant_excerpt(&pages(), max);
            assert!(e.chars().count() <= max, "{max}: {e:?}");
            assert!(full.starts_with(&e));
        }
    }
}
