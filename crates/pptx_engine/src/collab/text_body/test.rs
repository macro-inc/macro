use super::*;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

fn body(paragraphs: &str) -> String {
    format!(
        r#"<p:txBody xmlns:a="{A}" xmlns:p="{P}"><a:bodyPr wrap="square"/><a:lstStyle/>{paragraphs}</p:txBody>"#
    )
}

fn read(xml: &str) -> TextBody {
    TextBody::from_fragment(xml).expect("a supported body")
}

fn text(b: &TextBody) -> String {
    b.chars.iter().map(|c| c.ch).collect()
}

#[test]
fn reads_runs_breaks_fields_and_paragraph_ends() {
    let b = read(&body(concat!(
        r#"<a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-US" b="1"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:rPr><a:t>Hi</a:t></a:r>"#,
        r#"<a:br><a:rPr lang="en-US"/></a:br><a:fld id="{1}" type="slidenum"><a:rPr lang="en-US"/><a:t>7</a:t></a:fld></a:p>"#,
        r#"<a:p><a:endParaRPr lang="en-US" dirty="0"/></a:p>"#
    )));
    assert_eq!(text(&b), "Hi\u{b}7\n\n");
    assert_eq!(b.chars[0].attrs.get("ra:b").map(String::as_str), Some("1"));
    assert!(b.chars[0].attrs["r:solidFill"].contains("FF0000"));
    assert!(!b.chars[2].attrs.contains_key("ra:b"));
    assert!(b.chars[3].attrs["fld"].contains("slidenum"));
    // Marks don't repeat the namespaces the body declares.
    assert!(!b.chars[0].attrs["r:solidFill"].contains("xmlns"));
    assert!(!b.chars[3].attrs["fld"].contains("<a:t>"));
    assert!(b.chars[4].attrs["p"].contains("ctr"));
    assert!(b.chars[5].attrs["e"].contains("dirty"));
}

#[test]
fn writing_and_reading_back_keeps_the_content() {
    let b = read(&body(concat!(
        r#"<a:p><a:pPr lvl="1"/><a:r><a:rPr lang="en-US" sz="2400"><a:latin typeface="Arial"/><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:rPr><a:t>A &amp; B</a:t></a:r>"#,
        r#"<a:r><a:t>plain</a:t></a:r><a:br/><a:fld id="{2}" type="datetime1"><a:t>12/4</a:t></a:fld></a:p>"#,
        r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#
    )));
    let again = read(&b.to_xml());
    assert_eq!(again, b);
    // rPr children are written in schema order whatever order they came in.
    let xml = b.to_xml();
    assert!(xml.find("solidFill") < xml.find("latin"), "{xml}");
}

#[test]
fn the_raw_guard_keeps_untouched_bodies_byte_identical() {
    // Written the way PowerPoint writes it, with spacing the writer would drop.
    let raw = body(r#"<a:p><a:r><a:rPr  lang="en-US"   b="1" /><a:t>Title</a:t></a:r></a:p>"#);
    let b = read(&raw);
    let hash = b.hash();
    assert_eq!(b.guarded_xml(&raw, &hash), raw);

    let mut typed = b.clone();
    typed.apply(&[
        DeltaOp::Retain {
            retain: 5,
            attributes: BTreeMap::new(),
        },
        DeltaOp::Insert {
            insert: "!".into(),
            attributes: b.chars[0].attrs.clone(),
        },
    ]);
    let written = typed.guarded_xml(&raw, &hash);
    assert_ne!(written, raw);
    assert_eq!(text(&read(&written)), "Title!\n");

    // Typing it back to what it was writes the original bytes again.
    let mut undone = typed.clone();
    undone.apply(&[
        DeltaOp::Retain {
            retain: 5,
            attributes: BTreeMap::new(),
        },
        DeltaOp::Delete { delete: 1 },
    ]);
    assert_eq!(undone.guarded_xml(&raw, &hash), raw);
}

fn plain(s: &str) -> Vec<Char> {
    s.chars()
        .map(|ch| Char {
            ch,
            attrs: Attrs::new(),
        })
        .collect()
}

#[test]
fn diffs_are_minimal_and_apply_back() {
    let old = plain("Hello world\n");
    let typed = plain("Hello brave world\n");
    let d = diff(&old, &typed);
    assert_eq!(
        d,
        vec![
            DeltaOp::Retain {
                retain: 6,
                attributes: BTreeMap::new()
            },
            DeltaOp::Insert {
                insert: "brave ".into(),
                attributes: Attrs::new()
            },
        ]
    );
    assert_eq!(apply(&old, &d), typed);

    // Enter in the middle of a paragraph is one inserted paragraph end.
    let split = plain("Hello\n world\n");
    assert_eq!(apply(&old, &diff(&old, &split)), split);

    // Bold on "world" is a retain with an attribute, no text change.
    let mut bold = old.clone();
    for c in &mut bold[6..11] {
        c.attrs.insert("ra:b".into(), "1".into());
    }
    let d = diff(&old, &bold);
    assert!(
        d.iter().all(|op| matches!(op, DeltaOp::Retain { .. })),
        "{d:?}"
    );
    assert_eq!(apply(&old, &d), bold);

    // Deleting across a paragraph end joins the paragraphs.
    let joined = plain("Hellold\n");
    assert_eq!(apply(&old, &diff(&old, &joined)), joined);
}

/// Two people's deltas against the same text, applied in either order with
/// the usual transform, converge; this is what Loro does for the text, here
/// checked against the codec: both orders write the same XML.
#[test]
fn concurrent_typing_and_enter_both_survive() {
    let base = read(&body(
        r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>Quarterly results</a:t></a:r></a:p>"#,
    ));
    let attrs = base.chars[0].attrs.clone();
    // Alice types "strong " before "results"; Bob presses Enter after "Quarterly".
    let alice = vec![
        DeltaOp::Retain {
            retain: 10,
            attributes: BTreeMap::new(),
        },
        DeltaOp::Insert {
            insert: "strong ".into(),
            attributes: attrs.clone(),
        },
    ];
    // The paragraph end Bob's editor writes, as the codec reads one.
    let bob_end = read(&body(r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#)).chars[0]
        .attrs
        .clone();
    let bob = vec![
        DeltaOp::Retain {
            retain: 9,
            attributes: BTreeMap::new(),
        },
        DeltaOp::Insert {
            insert: "\n".into(),
            attributes: bob_end,
        },
    ];
    // Bob's insert comes before Alice's position: shift Alice by one.
    let alice_after_bob = vec![
        DeltaOp::Retain {
            retain: 11,
            attributes: BTreeMap::new(),
        },
        DeltaOp::Insert {
            insert: "strong ".into(),
            attributes: attrs,
        },
    ];
    let mut one = base.clone();
    one.apply(&alice);
    // Alice's insert is after Bob's position: Bob's delta is unchanged.
    one.apply(&bob);
    let mut two = base.clone();
    two.apply(&bob);
    two.apply(&alice_after_bob);
    assert_eq!(one, two);
    assert_eq!(text(&one), "Quarterly\n strong results\n");
    assert_eq!(read(&one.to_xml()), one);
}

#[test]
fn deltas_convert_to_and_from_utf16_counts() {
    let base = plain("a🎉b\n");
    let delta = diff(&base, &plain("a🎉Xb\n"));
    // Two characters before the insert are three UTF-16 units.
    let wide = to_utf16(&base, &delta);
    assert!(
        matches!(wide[0], DeltaOp::Retain { retain: 3, .. }),
        "{wide:?}"
    );
    assert_eq!(from_utf16(&base, &wide), Some(delta));
    // A count that splits the emoji, or runs past the end, doesn't fit.
    assert_eq!(from_utf16(&base, &[DeltaOp::Delete { delete: 2 }]), None);
    assert_eq!(
        from_utf16(
            &base,
            &[DeltaOp::Retain {
                retain: 9,
                attributes: BTreeMap::new()
            }]
        ),
        None
    );
}
