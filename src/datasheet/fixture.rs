//! Test fixture: a generated PDF of the **fictional** datasheet `example-mosfet-650v`.
//!
//! FIXTURE ONLY. Every number in this file is made up for the tests of the datasheet import.
//! It describes no real part and must never be used as component data (AGENTS.md rule 9).
//!
//! The PDF is written by hand (PDF 1.4, standard fonts Helvetica with WinAnsiEncoding and Symbol
//! for "Ω", one content stream per page). Table rows are laid out in cells at fixed x
//! positions and symbols use subscripts (smaller font, text rise), like a real datasheet.

/// One text run: font (`1` Helvetica, `2` Symbol), subscript flag, text.
type Run = (u8, bool, &'static str);

/// A cell of a row: x position in pt and its runs.
type Cell = (f64, Vec<Run>);

/// Plain Helvetica run.
fn t(s: &'static str) -> Run {
    (1, false, s)
}

/// Subscript Helvetica run.
fn sub(s: &'static str) -> Run {
    (1, true, s)
}

/// Symbol-font run ("W" is Ω in the Symbol encoding).
fn sym(s: &'static str) -> Run {
    (2, false, s)
}

/// A table row: parameter, symbol, conditions, min, typ, max, unit.
fn row(
    param: &'static str,
    symbol: Vec<Run>,
    cond: Vec<Run>,
    values: [&'static str; 3],
    unit: Vec<Run>,
) -> Vec<Cell> {
    vec![
        (40.0, vec![t(param)]),
        (190.0, symbol),
        (240.0, cond),
        (440.0, vec![t(values[0])]),
        (475.0, vec![t(values[1])]),
        (510.0, vec![t(values[2])]),
        (545.0, unit),
    ]
}

fn line(s: &'static str) -> Vec<Cell> {
    vec![(40.0, vec![t(s)])]
}

/// Pages of the fictional datasheet as rows of cells.
fn pages() -> Vec<Vec<Vec<Cell>>> {
    let v_ds = || vec![t("V"), sub("DS")];
    let i_d = || vec![t("I"), sub("D")];
    let switching_cond = || {
        vec![
            t("V"),
            sub("DS"),
            t(" = 400 V, I"),
            sub("D"),
            t(" = 15 A, R"),
            sub("G"),
            t(" = 10 "),
            sym("W"),
            t(", T"),
            sub("j"),
            t(" = 25 \u{b0}C"),
        ]
    };
    let micro_j = || vec![t("\u{b5}J")];
    let page1 = vec![
        line("example-mosfet-650v 650 V N-channel power MOSFET"),
        line("FIXTURE: fictional datasheet for Jouleon tests. All values are made up."),
        line("Manufacturer: Example Semiconductors (fictional)"),
        line("Document number: EX-DS-0001 Revision 1.2 2026-11-30"),
        line("Maximum ratings"),
        vec![
            (40.0, vec![t("Parameter")]),
            (190.0, vec![t("Symbol")]),
            (240.0, vec![t("Conditions")]),
            (475.0, vec![t("Value")]),
            (545.0, vec![t("Unit")]),
        ],
        row(
            "Drain-source voltage",
            v_ds(),
            vec![],
            ["", "650", ""],
            vec![t("V")],
        ),
        row(
            "Continuous drain current",
            i_d(),
            vec![t("T"), sub("C"), t(" = 25 \u{b0}C")],
            ["", "30", ""],
            vec![t("A")],
        ),
        row(
            "Pulsed drain current",
            vec![t("I"), sub("D,pulse")],
            vec![t("t"), sub("p"), t(" = 10 \u{b5}s")],
            ["", "90", ""],
            vec![t("A")],
        ),
        line("Thermal characteristics"),
        row(
            "Thermal resistance, junction - case",
            vec![t("R"), sub("th(j-c)")],
            vec![],
            ["\u{96}", "0.45", "0.55"],
            vec![t("K/W")],
        ),
    ];
    let page2 = vec![
        line("example-mosfet-650v FIXTURE (fictional values)"),
        line("Static characteristics"),
        row(
            "Drain-source on-state resistance",
            vec![t("R"), sub("DS(on)")],
            vec![
                t("V"),
                sub("GS"),
                t(" = 10 V, I"),
                sub("D"),
                t(" = 15 A, T"),
                sub("j"),
                t(" = 25 \u{b0}C"),
            ],
            ["\u{96}", "45", "60"],
            vec![t("m"), sym("W")],
        ),
        row(
            "",
            vec![],
            vec![
                t("V"),
                sub("GS"),
                t(" = 10 V, I"),
                sub("D"),
                t(" = 15 A, T"),
                sub("j"),
                t(" = 150 \u{b0}C"),
            ],
            ["\u{96}", "98", "\u{96}"],
            vec![t("m"), sym("W")],
        ),
        row(
            "Total gate charge",
            vec![t("Q"), sub("g")],
            vec![
                t("V"),
                sub("DS"),
                t(" = 400 V, I"),
                sub("D"),
                t(" = 15 A, V"),
                sub("GS"),
                t(" = 0 to 10 V"),
            ],
            ["\u{96}", "68", "\u{96}"],
            vec![t("nC")],
        ),
        line("Body diode"),
        row(
            "Diode forward voltage",
            vec![t("V"), sub("SD")],
            vec![
                t("V"),
                sub("GS"),
                t(" = 0 V, I"),
                sub("F"),
                t(" = 15 A, T"),
                sub("j"),
                t(" = 25 \u{b0}C"),
            ],
            ["\u{96}", "0.9", "1.2"],
            vec![t("V")],
        ),
        row(
            "Reverse recovery charge",
            vec![t("Q"), sub("rr")],
            vec![
                t("V"),
                sub("R"),
                t(" = 400 V, I"),
                sub("F"),
                t(" = 15 A, di"),
                sub("F"),
                t("/dt = 100 A/\u{b5}s"),
            ],
            ["\u{96}", "450", "\u{96}"],
            vec![t("nC")],
        ),
    ];
    let page3 = vec![
        line("example-mosfet-650v FIXTURE (fictional values)"),
        line("Switching characteristics"),
        row(
            "Turn-on energy",
            vec![t("E"), sub("on")],
            switching_cond(),
            ["\u{96}", "120", "\u{96}"],
            micro_j(),
        ),
        row(
            "Turn-off energy",
            vec![t("E"), sub("off")],
            switching_cond(),
            ["\u{96}", "35", "\u{96}"],
            micro_j(),
        ),
        row(
            "Total switching energy",
            vec![t("E"), sub("ts")],
            switching_cond(),
            ["\u{96}", "155", "\u{96}"],
            micro_j(),
        ),
        line("Figure 7: transient thermal impedance (curve not reproduced in this fixture)"),
    ];
    vec![page1, page2, page3]
}

/// Encodes text as a PDF literal string in a single-byte encoding (WinAnsi / Symbol). The
/// fixture uses only characters that exist in WinAnsiEncoding.
fn pdf_string(s: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in s.chars() {
        let b = match c {
            '\u{96}' => 0x96, // en dash in WinAnsi (written as its code point here)
            c if (c as u32) < 0x100 => c as u32 as u8,
            other => panic!("fixture character {other:?} is not in WinAnsiEncoding"),
        };
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

fn content_stream(rows: &[Vec<Cell>]) -> Vec<u8> {
    let mut s = Vec::new();
    let mut y = 800.0;
    for r in rows {
        for (x, runs) in r {
            if runs.iter().all(|(_, _, text)| text.is_empty()) {
                continue;
            }
            s.extend_from_slice(format!("BT 1 0 0 1 {x} {y} Tm\n").as_bytes());
            for (font, subscript, text) in runs {
                let (size, rise) = if *subscript { (6.0, -2.0) } else { (9.0, 0.0) };
                s.extend_from_slice(format!("/F{font} {size} Tf {rise} Ts ").as_bytes());
                s.extend_from_slice(&pdf_string(text));
                s.extend_from_slice(b" Tj\n");
            }
            s.extend_from_slice(b"ET\n");
        }
        y -= 18.0;
    }
    s
}

/// The fixture PDF as bytes.
pub(crate) fn example_mosfet_650v_pdf() -> Vec<u8> {
    let pages = pages();
    let n = pages.len();
    // Objects: 1 catalog, 2 pages, 3 Helvetica, 4 Symbol, then (page, content) per page.
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..n).map(|k| format!("{} 0 R", 5 + 2 * k)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Symbol >>".to_vec());
    for (k, rows) in pages.iter().enumerate() {
        let content_id = 6 + 2 * k;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
                 /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        );
        let stream = content_stream(rows);
        let mut obj = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        obj.extend_from_slice(&stream);
        obj.extend_from_slice(b"\nendstream");
        objects.push(obj);
    }
    let mut pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (k, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        pdf.extend_from_slice(obj);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}
