//! Deterministic extraction of a [`DatasheetCandidate`] from page texts (no model).
//!
//! Works line by line on table rows of the form
//! `<parameter> <symbol> <conditions> <min> <typ> <max> <unit>`, as most datasheets print
//! them (and as text extraction returns them):
//!
//! 1. Tokens are split at whitespace, around `=` and between a number and a glued unit.
//! 2. Conditions `<symbol> = <number> [to <number>] <unit>` are taken out (symbol: up to two
//!    short tokens before `=`, stopping at a comma).
//! 3. The label (text before the first condition or number) selects the key, see [`match_key`].
//! 4. The remaining numbers and dashes are the value columns; the last token the unit, which
//!    must be a unit of the key's dimension. With three columns (min/typ/max) the typical value
//!    is used, else the maximum; ambiguous layouts are marked [`Statistic::Unknown`] with a note.
//! 5. A row without label but with conditions continues the key of the row above (e.g. the
//!    R_DS(on) row at T_j = 150 °C below the 25 °C row).
//!
//! When a key is found in several rows, the choice is: R_DS(on) with an explicit T_j = 25 °C
//! condition before one without T_j; for the "hot" R_DS(on) the highest T_j; switching
//! energies at 25 °C for a MOSFET (the MOSFET record has no energy temperature dependence),
//! at the highest T_j for an IGBT (application-note practice); otherwise the first row.
//! Every value is [`FieldStatus::Unconfirmed`] with page and quote; nothing is guessed.

use super::checks::cross_check;
use super::keys::{FieldKey, Requirement};
use super::units::{exponent_to_si, guess_dimension, scale};
use super::{
    CandidateField, Condition, DatasheetCandidate, DeviceKind, FieldStatus, Origin, Statistic,
};

/// Longest quote stored per value (characters).
const MAX_QUOTE_CHARS: usize = 240;

/// A token of a line.
#[derive(Debug, Clone, PartialEq)]
struct Tok {
    text: String,
    /// The token was followed by a comma or semicolon in the source.
    comma: bool,
}

/// A parsed table row.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Row {
    /// Label text (before conditions and values), compacted for matching.
    pub label: String,
    pub conditions: Vec<Condition>,
    /// Value columns: number or `None` for a dash.
    pub slots: Vec<Option<f64>>,
    /// Unit token after the values, as printed.
    pub unit: Option<String>,
}

fn is_dash(s: &str) -> bool {
    matches!(s, "-" | "\u{2013}" | "\u{2014}" | "\u{2212}" | "--")
}

fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim_end_matches([',', ';']);
    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let s = s.replace('\u{2212}', "-");
    // Plain decimal numbers only (with an optional exponent); "650v" or "1.2.3" are not numbers.
    if !s
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Splits a glued number and unit (`"10V"`, `"25°C"`, `"45mΩ"`) into two tokens.
fn split_glued(t: &str) -> Vec<String> {
    let end = t
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == '.')
        .last()
        .map(|(i, c)| i + c.len_utf8());
    match end {
        Some(e) if e < t.len() && t[..e].chars().any(|c| c.is_ascii_digit()) => {
            let (num, unit) = t.split_at(e);
            if guess_dimension(unit.trim_end_matches([',', ';'])).is_some() {
                vec![num.to_owned(), unit.to_owned()]
            } else {
                vec![t.to_owned()]
            }
        }
        _ => vec![t.to_owned()],
    }
}

fn tokenize(line: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    for raw in line.split_whitespace() {
        // Split around '=' so "VGS=10V" becomes "VGS", "=", "10V".
        let mut parts = Vec::new();
        let mut rest = raw;
        while let Some(i) = rest.find('=') {
            if i > 0 {
                parts.push(&rest[..i]);
            }
            parts.push("=");
            rest = &rest[i + 1..];
        }
        if !rest.is_empty() {
            parts.push(rest);
        }
        for p in parts {
            for s in split_glued(p) {
                let comma = s.ends_with(',') || s.ends_with(';');
                let text = s.trim_end_matches([',', ';']).to_owned();
                if !text.is_empty() {
                    toks.push(Tok { text, comma });
                } else if let Some(last) = toks.last_mut() {
                    last.comma = true;
                }
            }
        }
    }
    toks
}

/// Lower-case letters, digits and parentheses only (for label matching).
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '(' | ')'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Parses one line into a [`Row`].
pub(crate) fn parse_row(line: &str) -> Row {
    let toks = tokenize(line);
    let mut used = vec![false; toks.len()];
    let mut conditions = Vec::new();
    let mut first_cond = None;
    let mut last_cond_end = None;
    for i in 0..toks.len() {
        if toks[i].text != "=" || used[i] {
            continue;
        }
        // Symbol: the token before '=', plus one more before it when that is a single letter
        // or a differential prefix ("V GS", "T j", "di F/dt"), never across a comma or a
        // number.
        let mut start = i;
        while start > 0 {
            let t = &toks[start - 1];
            let n = i - (start - 1);
            if used[start - 1]
                || t.comma
                || parse_number(&t.text).is_some()
                || is_dash(&t.text)
                || n > 2
                || (n == 2
                    && t.text.chars().count() != 1
                    && !matches!(t.text.as_str(), "di" | "dv" | "du"))
            {
                break;
            }
            start -= 1;
        }
        if start == i {
            continue;
        }
        let Some(mut value) = toks.get(i + 1).and_then(|t| parse_number(&t.text)) else {
            continue;
        };
        let mut end = i + 1;
        // Range "0 to 10 V": keep the upper value.
        if !toks[end].comma
            && matches!(
                toks.get(end + 1).map(|t| t.text.as_str()),
                Some("to" | "..." | "…")
            )
        {
            if let Some(v2) = toks.get(end + 2).and_then(|t| parse_number(&t.text)) {
                value = v2;
                end += 2;
            }
        }
        let mut unit_doc = String::new();
        let mut unit_si = String::new();
        let mut exp = 0;
        if !toks[end].comma {
            if let Some(t) = toks.get(end + 1) {
                if let Some((dim, e)) = guess_dimension(&t.text) {
                    unit_doc = t.text.clone();
                    unit_si = dim.si_unit().to_owned();
                    exp = e;
                    end += 1;
                }
            }
        }
        for u in &mut used[start..=end] {
            *u = true;
        }
        first_cond.get_or_insert(start);
        last_cond_end = Some(end);
        let symbol: String = toks[start..i].iter().map(|t| t.text.as_str()).collect();
        conditions.push(Condition {
            symbol,
            value_si: scale(value, exp),
            unit_si,
            unit_in_document: unit_doc,
        });
    }
    // Label: unused tokens before the first condition or the first number.
    let first_number = toks
        .iter()
        .enumerate()
        .position(|(k, t)| !used[k] && parse_number(&t.text).is_some());
    let mut label_end = match (first_cond, first_number) {
        (Some(c), Some(n)) => c.min(n),
        (Some(c), None) => c,
        (None, Some(n)) => n,
        (None, None) => toks.len(),
    };
    // Dashes right before the first value are empty columns, not part of the label.
    while label_end > 0 && is_dash(&toks[label_end - 1].text) && first_cond.is_none() {
        label_end -= 1;
    }
    let label: String = toks[..label_end]
        .iter()
        .enumerate()
        .filter(|(k, _)| !used[*k])
        .map(|(_, t)| t.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    // Values: unused numbers and dashes after the label and the conditions; unit: last token.
    let value_start = last_cond_end.map_or(label_end, |e| (e + 1).max(label_end));
    let mut slots = Vec::new();
    let mut unit = None;
    for (k, t) in toks.iter().enumerate().skip(value_start) {
        if used[k] {
            continue;
        }
        if let Some(x) = parse_number(&t.text) {
            slots.push(Some(x));
        } else if is_dash(&t.text) {
            slots.push(None);
        } else if k + 1 == toks.len() {
            unit = Some(t.text.clone());
        }
    }
    Row {
        label: compact(&label),
        conditions,
        slots,
        unit,
    }
}

fn has_any(s: &str, pats: &[&str]) -> bool {
    pats.iter().any(|p| s.contains(p))
}

fn ends_any(s: &str, pats: &[&str]) -> bool {
    pats.iter().any(|p| s.ends_with(p))
}

/// Key of a row label (compacted: lower case, letters, digits, parentheses). Descriptive names
/// and symbols are both accepted; pulsed, peak, leakage and partial values are excluded.
pub(crate) fn match_key(label: &str) -> Option<FieldKey> {
    let l = label;
    if l.is_empty() {
        return None;
    }
    if has_any(l, &["rth(jc)", "rthjc", "junctioncase", "junctiontocase"]) {
        return Some(if has_any(l, &["diode", "fwd", "rthjcd", "(jc)d"]) {
            FieldKey::RThJcDiode
        } else {
            FieldKey::RThJc
        });
    }
    if has_any(l, &["turnonenergy", "turnonswitchingenergy", "turnonloss"]) || l.ends_with("eon") {
        return Some(FieldKey::EOn);
    }
    if has_any(
        l,
        &["turnoffenergy", "turnoffswitchingenergy", "turnoffloss"],
    ) || l.ends_with("eoff")
    {
        return Some(FieldKey::EOff);
    }
    if has_any(l, &["totalswitchingenergy"]) || l.ends_with("ets") {
        return Some(FieldKey::ETs);
    }
    // Not a bare "erec": "reverserecovery" contains it.
    if has_any(l, &["reverserecoveryenergy"]) || l.ends_with("erec") {
        return Some(FieldKey::ERec);
    }
    if has_any(l, &["reverserecoverycharge", "qrr"]) {
        return Some(FieldKey::QRr);
    }
    if has_any(
        l,
        &["rds(on)", "rdson", "onstateresistance", "onresistance"],
    ) {
        return Some(FieldKey::RDsOn25);
    }
    if has_any(l, &["vce(sat)", "vcesat", "saturationvoltage"]) {
        return Some(FieldKey::VCeSat);
    }
    if (has_any(l, &["totalgatecharge", "qg(tot)", "qgtot"]) || l.ends_with("qg"))
        && !has_any(l, &["gatesource", "gatedrain", "plateau"])
    {
        return Some(FieldKey::QG);
    }
    if has_any(l, &["forwardvoltage"]) || ends_any(l, &["vf", "vsd", "vf(typ)"]) {
        return Some(FieldKey::VF);
    }
    if has_any(
        l,
        &[
            "breakdown",
            "(br)",
            "dvdt",
            "slope",
            "gatesource",
            "gateemitter",
        ],
    ) {
        return None;
    }
    if has_any(l, &["collectoremittervoltage", "vces"]) {
        return Some(FieldKey::VCesMax);
    }
    if has_any(l, &["drainsourcevoltage"]) || ends_any(l, &["vds", "vdss"]) {
        return Some(FieldKey::VDsMax);
    }
    let pulsed = has_any(
        l,
        &[
            "pulse",
            "peak",
            "leakage",
            "cutoff",
            "zerogate",
            "repetitive",
            "avalanche",
            "idss",
            "idm",
            "icm",
            "icrm",
            "ices",
            "reverse",
            "diode",
        ],
    );
    if !pulsed && (has_any(l, &["collectorcurrent", "icnom"]) || l.ends_with("ic")) {
        return Some(FieldKey::ICNom);
    }
    if !pulsed && (has_any(l, &["draincurrent"]) || l.ends_with("id")) {
        return Some(FieldKey::IDNom);
    }
    None
}

/// Kind of the condition symbol (compacted), for the switching test point.
fn condition_is(c: &Condition, what: FieldKey) -> bool {
    let s = compact(&c.symbol);
    match what {
        FieldKey::ETestCurrent => matches!(s.as_str(), "id" | "ic" | "if" | "icnom" | "i"),
        FieldKey::ETestVoltage => matches!(
            s.as_str(),
            "vds" | "vce" | "vdd" | "vcc" | "vdc" | "vr" | "vd" | "vbus" | "v"
        ),
        FieldKey::ETestTJ => matches!(s.as_str(), "tj" | "tvj" | "tvjop"),
        FieldKey::ETestRG => s.starts_with("rg"),
        _ => false,
    }
}

fn condition_value(conds: &[Condition], what: FieldKey) -> Option<&Condition> {
    conds.iter().find(|c| condition_is(c, what))
}

fn t_j(conds: &[Condition]) -> Option<f64> {
    condition_value(conds, FieldKey::ETestTJ).map(|c| c.value_si)
}

/// One row found for a key, before the choice among several rows.
#[derive(Debug, Clone)]
struct Found {
    field: CandidateField,
}

fn quote(line: &str) -> String {
    let q = line.split_whitespace().collect::<Vec<_>>().join(" ");
    q.chars().take(MAX_QUOTE_CHARS).collect()
}

/// Picks the value column: typical of min/typ/max, else maximum, else minimum.
fn pick_value(key: FieldKey, slots: &[Option<f64>]) -> Option<(f64, Statistic, Option<String>)> {
    let rating = matches!(
        key,
        FieldKey::VDsMax | FieldKey::VCesMax | FieldKey::IDNom | FieldKey::ICNom
    );
    match slots {
        [Some(x)] => Some((
            *x,
            if rating {
                Statistic::Rating
            } else {
                Statistic::Unknown
            },
            None,
        )),
        [min, typ, max] => match (min, typ, max) {
            (_, Some(t), _) => Some((*t, Statistic::Typ, None)),
            (_, None, Some(m)) => Some((*m, Statistic::Max, None)),
            (Some(m), None, None) => Some((*m, Statistic::Min, None)),
            _ => None,
        },
        _ => {
            let n = slots.iter().flatten().count();
            let x = slots.iter().flatten().next()?;
            Some((
                *x,
                Statistic::Unknown,
                (n > 1 || slots.len() > 1).then(|| {
                    format!(
                        "{} value columns found; the first number was taken, check which column it is",
                        slots.len()
                    )
                }),
            ))
        }
    }
}

/// Extracts a candidate from page texts (element `k` is page `k + 1`), for example the output
/// of [`super::extract_pages`].
///
/// Metadata: the title is the first non-empty line of page 1, the part number its first word
/// if that contains a digit, the revision the words after `Rev`/`Revision`/`Version`, the
/// manufacturer the text after `Manufacturer:` and the document number the word after
/// `Document number`/`Doc. No.` (all on the first two pages; empty when not found). The device
/// kind is IGBT when an IGBT key (V_CES, I_C, V_CE(sat)) or the word "IGBT" is found, else
/// MOSFET.
pub fn extract_candidate(pages: &[String]) -> DatasheetCandidate {
    let mut found: Vec<Found> = Vec::new();
    let mut igbt_hint = false;
    for (p, text) in pages.iter().enumerate() {
        let page = p as u32 + 1;
        let mut last_key: Option<FieldKey> = None;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            if line
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w.eq_ignore_ascii_case("igbt"))
            {
                igbt_hint = true;
            }
            let row = parse_row(line);
            let key = match match_key(&row.label) {
                Some(k) => Some(k),
                // Continuation row: no label, own conditions and values.
                None if row.label.is_empty() && !row.conditions.is_empty() => last_key,
                None => {
                    last_key = None;
                    None
                }
            };
            let Some(mut key) = key else { continue };
            last_key = Some(key);
            if matches!(key, FieldKey::VCesMax | FieldKey::ICNom | FieldKey::VCeSat) {
                igbt_hint = true;
            }
            let Some(unit) = &row.unit else { continue };
            let Some(exp) = exponent_to_si(unit, key.spec().dimension) else {
                continue;
            };
            let Some((value, statistic, note)) = pick_value(key, &row.slots) else {
                continue;
            };
            let mut note = note;
            if key == FieldKey::RDsOn25 {
                match t_j(&row.conditions) {
                    Some(t) if (t - 25.0).abs() > 0.5 => key = FieldKey::RDsOnHot,
                    Some(_) => {}
                    None => {
                        note.get_or_insert_with(|| {
                            "no T_j condition on this row; check that the value holds at 25 °C \
                             (table header)"
                                .into()
                        });
                    }
                }
            }
            found.push(Found {
                field: CandidateField {
                    key,
                    value_si: scale(value, exp),
                    unit_in_document: unit.clone(),
                    statistic,
                    conditions: row.conditions.clone(),
                    page: Some(page),
                    quote: quote(line),
                    origin: Origin::Heuristic,
                    status: FieldStatus::Unconfirmed,
                    note,
                },
            });
        }
    }
    let device_kind = if igbt_hint {
        DeviceKind::Igbt
    } else {
        DeviceKind::Mosfet
    };
    let mut fields: Vec<CandidateField> = Vec::new();
    for key in FieldKey::all() {
        if key.spec().requirement(device_kind) == Requirement::NotApplicable {
            continue;
        }
        let rows: Vec<&Found> = found.iter().filter(|f| f.field.key == key).collect();
        let Some(best) = choose(key, device_kind, &rows) else {
            continue;
        };
        let mut field = best.field.clone();
        if rows.len() > 1 {
            let pages: Vec<String> = rows
                .iter()
                .filter_map(|f| f.field.page)
                .map(|p| p.to_string())
                .collect();
            let more = format!(
                "{} rows found (pages {}); this one was chosen, check the conditions",
                rows.len(),
                pages.join(", ")
            );
            field.note = Some(match field.note {
                Some(n) => format!("{n}; {more}"),
                None => more,
            });
        }
        fields.push(field);
    }
    add_test_point(&mut fields);
    let mut candidate = metadata(pages, device_kind);
    candidate.fields = fields;
    if candidate.field(FieldKey::ETs).is_some()
        && (candidate.field(FieldKey::EOn).is_none() || candidate.field(FieldKey::EOff).is_none())
    {
        candidate.notes.push(
            "only the total switching energy E_ts was found; it cannot be split into E_on and \
             E_off without the datasheet's separate values"
                .into(),
        );
    }
    for finding in cross_check(&candidate) {
        if let Some(f) = candidate.fields.iter_mut().find(|f| f.key == finding.key) {
            f.note = Some(match f.note.take() {
                Some(n) => format!("{n}; {}", finding.message),
                None => finding.message.clone(),
            });
        }
        candidate.notes.push(finding.message);
    }
    candidate
}

/// Chooses among several rows of one key (rules in the module documentation).
fn choose<'a>(key: FieldKey, kind: DeviceKind, rows: &[&'a Found]) -> Option<&'a Found> {
    let tj = |f: &Found| t_j(&f.field.conditions);
    let first_max = |score: &dyn Fn(&Found) -> f64| {
        let mut best: Option<(&'a Found, f64)> = None;
        for f in rows {
            let s = score(f);
            if best.is_none_or(|(_, b)| s > b) {
                best = Some((*f, s));
            }
        }
        best.map(|(f, _)| f)
    };
    match key {
        FieldKey::RDsOn25 => first_max(&|f| if tj(f).is_some() { 1.0 } else { 0.0 }),
        FieldKey::RDsOnHot => first_max(&|f| tj(f).unwrap_or(f64::NEG_INFINITY)),
        FieldKey::EOn | FieldKey::EOff | FieldKey::ETs | FieldKey::ERec => match kind {
            DeviceKind::Mosfet => first_max(&|f| {
                tj(f).map_or(0.0, |t| if (t - 25.0).abs() <= 0.5 { 2.0 } else { 1.0 })
            }),
            DeviceKind::Igbt => first_max(&|f| tj(f).unwrap_or(f64::NEG_INFINITY)),
        },
        _ => rows.first().copied(),
    }
}

/// Adds the `e_test_*` fields from the conditions of the chosen E_on row (or E_rec row).
fn add_test_point(fields: &mut Vec<CandidateField>) {
    let Some(src) = fields
        .iter()
        .find(|f| f.key == FieldKey::EOn)
        .or_else(|| fields.iter().find(|f| f.key == FieldKey::ERec))
        .cloned()
    else {
        return;
    };
    let src_symbol = src.key.spec().symbol;
    for key in [
        FieldKey::ETestCurrent,
        FieldKey::ETestVoltage,
        FieldKey::ETestTJ,
        FieldKey::ETestRG,
    ] {
        let Some(c) = condition_value(&src.conditions, key) else {
            continue;
        };
        // The condition's unit must be one of the key's dimension.
        if exponent_to_si(&c.unit_in_document, key.spec().dimension).is_none() {
            continue;
        }
        fields.push(CandidateField {
            key,
            value_si: c.value_si,
            unit_in_document: c.unit_in_document.clone(),
            statistic: Statistic::Condition,
            conditions: Vec::new(),
            page: src.page,
            quote: src.quote.clone(),
            origin: Origin::Heuristic,
            status: FieldStatus::Unconfirmed,
            note: Some(format!("test condition of {src_symbol} ({})", c.symbol)),
        });
    }
    // E_off conditions that differ from E_on's are worth a note.
    if let (Some(on), Some(off)) = (
        fields.iter().find(|f| f.key == FieldKey::EOn).cloned(),
        fields.iter_mut().find(|f| f.key == FieldKey::EOff),
    ) {
        if !off.conditions.is_empty() && off.conditions != on.conditions {
            let n = "test conditions differ from the E_on row".to_string();
            off.note = Some(match off.note.take() {
                Some(o) => format!("{o}; {n}"),
                None => n,
            });
        }
    }
    fields.sort_by_key(|f| f.key);
}

fn metadata(pages: &[String], device_kind: DeviceKind) -> DatasheetCandidate {
    let first_lines: Vec<&str> = pages
        .iter()
        .take(2)
        .flat_map(|p| p.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let title: String = pages
        .first()
        .and_then(|p| p.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect();
    let part_number = title
        .split_whitespace()
        .next()
        .filter(|w| w.chars().any(|c| c.is_ascii_digit()))
        .unwrap_or_default()
        .to_owned();
    let after = |line: &str, prefixes: &[&str]| -> Option<String> {
        let lower = line.to_lowercase();
        prefixes.iter().find_map(|p| {
            lower.find(p).map(|i| {
                line.get(i + p.len()..)
                    .unwrap_or_default()
                    .trim_start_matches([':', '.', ' '])
                    .to_owned()
            })
        })
    };
    let mut manufacturer = String::new();
    let mut revision = String::new();
    let mut document_number = None;
    for l in &first_lines {
        if manufacturer.is_empty() {
            if let Some(m) = after(l, &["manufacturer:"]) {
                manufacturer = m;
            }
        }
        if document_number.is_none() {
            if let Some(d) = after(l, &["document number", "doc. no", "document no"]) {
                document_number = d.split_whitespace().next().map(str::to_owned);
            }
        }
        if revision.is_empty() {
            let words: Vec<&str> = l.split_whitespace().collect();
            if let Some(i) = words.iter().position(|w| {
                let w = w.to_lowercase();
                w == "rev" || w == "rev." || w == "revision" || w == "version"
            }) {
                if let Some(v) = words.get(i + 1) {
                    revision = format!("{} {}", words[i], v);
                }
            } else if let Some(w) = words
                .iter()
                .find(|w| w.to_lowercase().starts_with("rev.") && w.len() > 4)
            {
                revision = (*w).to_owned();
            }
        }
    }
    DatasheetCandidate {
        device_kind,
        part_number,
        manufacturer,
        document_title: title,
        document_number,
        revision,
        fields: Vec::new(),
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_with_conditions_and_three_columns() {
        let r = parse_row(
            "Drain-source on-state resistance RDS(on) VGS = 10 V, ID = 15 A, Tj = 25 °C – 45 60 mΩ",
        );
        assert_eq!(r.label, "drainsourceonstateresistancerds(on)");
        assert_eq!(r.slots, vec![None, Some(45.0), Some(60.0)]);
        assert_eq!(r.unit.as_deref(), Some("mΩ"));
        let syms: Vec<_> = r.conditions.iter().map(|c| c.symbol.as_str()).collect();
        assert_eq!(syms, ["VGS", "ID", "Tj"]);
        assert_eq!(r.conditions[2].value_si, 25.0);
        assert_eq!(r.conditions[2].unit_si, "°C");
    }

    #[test]
    fn glued_and_spaced_symbols() {
        let r = parse_row("E on V DS=400V, I D=15A, T j=125°C 0.2 mJ");
        assert_eq!(match_key(&r.label), Some(FieldKey::EOn));
        let syms: Vec<_> = r.conditions.iter().map(|c| c.symbol.as_str()).collect();
        assert_eq!(syms, ["VDS", "ID", "Tj"]);
        assert_eq!(r.slots, vec![Some(0.2)]);
        assert_eq!(r.unit.as_deref(), Some("mJ"));
    }

    #[test]
    fn range_condition_keeps_upper_value() {
        let r = parse_row("Total gate charge Qg VDS = 400 V, VGS = 0 to 10 V – 68 – nC");
        assert_eq!(r.conditions[1].symbol, "VGS");
        assert_eq!(r.conditions[1].value_si, 10.0);
        assert_eq!(r.slots, vec![None, Some(68.0), None]);
    }

    #[test]
    fn labels_select_keys() {
        let cases = [
            ("Drain-source voltage VDS", Some(FieldKey::VDsMax)),
            ("Continuous drain current ID", Some(FieldKey::IDNom)),
            ("Pulsed drain current ID,pulse", None),
            ("Collector-emitter voltage VCES", Some(FieldKey::VCesMax)),
            (
                "Collector-emitter saturation voltage VCE(sat)",
                Some(FieldKey::VCeSat),
            ),
            ("Gate-emitter voltage VGES", None),
            ("Drain-source breakdown voltage V(BR)DSS", None),
            (
                "Thermal resistance, junction - case Rth(j-c)",
                Some(FieldKey::RThJc),
            ),
            (
                "Diode thermal resistance, junction - case Rth(j-c)D",
                Some(FieldKey::RThJcDiode),
            ),
            ("Gate-source charge Qgs", None),
            ("Reverse recovery energy Erec", Some(FieldKey::ERec)),
            ("Diode forward voltage VSD", Some(FieldKey::VF)),
        ];
        for (label, want) in cases {
            assert_eq!(match_key(&compact(label)), want, "{label}");
        }
    }

    #[test]
    fn numbers_are_strict() {
        assert_eq!(parse_number("0.45"), Some(0.45));
        assert_eq!(parse_number("650v"), None);
        assert_eq!(parse_number("1.2.3"), None);
        assert_eq!(parse_number("-"), None);
        assert_eq!(parse_number("1e-3"), Some(1e-3));
    }
}
