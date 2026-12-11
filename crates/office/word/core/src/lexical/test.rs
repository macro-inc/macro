use opc_core::{AssetDescriptor, BlobRef, ContentType, Sha256Hex};

use super::{LexicalBlock, LexicalDocument, LexicalTextRun};
use crate::types::{HeadingLevel, TextFormatMask};

#[test]
fn markdown_roundtrip_preserves_headings_formatting_lists_quotes_code_tables_and_rules() {
    let md = "\
# Main Title

A paragraph with **bold**, *italic*, ~~strike~~, `code`, and [Macro](https://macro.com).

## Section Two

- First bullet
  - Nested bullet
1. Ordered item

> Quoted insight

```rust
fn main() {}
```

| Milestone | Fee |
| --- | --- |
| Kickoff | $10,000 |

---";

    let doc = LexicalDocument::from_markdown(md);
    assert_eq!(doc.blocks.len(), 10);

    assert!(matches!(
        &doc.blocks[0],
        LexicalBlock::Heading {
            level,
            ..
        } if *level == HeadingLevel::H1
    ));

    let LexicalBlock::Paragraph { runs } = &doc.blocks[1] else {
        panic!("expected paragraph at index 1");
    };
    assert!(
        runs.iter()
            .any(|r| r.text == "bold" && r.format == TextFormatMask::BOLD)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "italic" && r.format == TextFormatMask::ITALIC)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "strike" && r.format == TextFormatMask::STRIKETHROUGH)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "code" && r.format == TextFormatMask::CODE)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "Macro" && r.link_url.as_deref() == Some("https://macro.com"))
    );

    let rendered = doc.to_markdown();
    let reparsed = LexicalDocument::from_markdown(&rendered);
    assert_eq!(doc, reparsed);
}

#[test]
fn lexical_json_matches_packages_lexical_core_wire_shape() {
    let image_asset = AssetDescriptor {
        blob_ref: BlobRef::parse("sfs:img-1").expect("valid"),
        sha256: Sha256Hex::digest(b"png-bytes"),
        content_type: ContentType::parse("image/png").expect("valid"),
        byte_len: 9,
    };

    let doc = LexicalDocument::new(vec![
        LexicalBlock::Heading {
            level: HeadingLevel::H2,
            runs: vec![LexicalTextRun::plain("Overview")],
        },
        LexicalBlock::Paragraph {
            runs: vec![
                LexicalTextRun::formatted("Bold", TextFormatMask::BOLD | TextFormatMask::UNDERLINE),
                LexicalTextRun::link(" Docs", TextFormatMask::NONE, "https://docs.macro.com"),
            ],
        },
        LexicalBlock::ListItem {
            ordered: false,
            indent: 0,
            marker: "-".to_owned(),
            runs: vec![LexicalTextRun::plain("One")],
        },
        LexicalBlock::ListItem {
            ordered: false,
            indent: 1,
            marker: "-".to_owned(),
            runs: vec![LexicalTextRun::plain("Two")],
        },
        LexicalBlock::Quote {
            runs: vec![LexicalTextRun::plain("Quoted")],
        },
        LexicalBlock::CodeBlock {
            language: Some("rust".to_owned()),
            code: "let x = 1;".to_owned(),
        },
        LexicalBlock::Table {
            rows: vec![
                vec!["Col A".to_owned(), "Col B".to_owned()],
                vec!["Val 1".to_owned(), "Val 2".to_owned()],
            ],
        },
        LexicalBlock::HorizontalRule,
        LexicalBlock::Image {
            asset: image_asset,
            alt: "Diagram".to_owned(),
        },
    ]);

    let json = doc.to_lexical_json();
    let root = &json["root"];
    assert_eq!(root["type"], "root");
    assert_eq!(root["version"], 1);
    let children = root["children"].as_array().expect("root children array");
    // Two consecutive unordered list items group into one `list` node.
    assert_eq!(children.len(), 8);
    assert_eq!(children[0]["type"], "heading");
    assert_eq!(children[0]["tag"], "h2");
    assert_eq!(children[1]["type"], "paragraph");
    assert_eq!(children[1]["children"][0]["type"], "text");
    assert_eq!(children[1]["children"][0]["format"], 9); // BOLD(1) | UNDERLINE(8)
    assert_eq!(children[1]["children"][1]["type"], "link");
    assert_eq!(children[1]["children"][1]["url"], "https://docs.macro.com");
    assert_eq!(children[2]["type"], "list");
    assert_eq!(children[2]["listType"], "bullet");
    assert_eq!(children[2]["children"].as_array().expect("items").len(), 2);
    assert_eq!(children[2]["children"][1]["type"], "listitem");
    assert_eq!(children[2]["children"][1]["indent"], 1);
    assert_eq!(children[3]["type"], "quote");
    assert_eq!(children[4]["type"], "code");
    assert_eq!(children[4]["language"], "rust");
    assert_eq!(children[5]["type"], "table");
    assert_eq!(children[5]["children"][0]["type"], "tablerow");
    assert_eq!(
        children[5]["children"][0]["children"][0]["type"],
        "tablecell"
    );
    assert_eq!(children[6]["type"], "horizontalrule");
    assert_eq!(children[7]["type"], "image");
    assert_eq!(children[7]["altText"], "Diagram");
    assert_eq!(children[7]["src"], "sfs:img-1");
}

#[test]
fn markdown_handles_csharp_headings_escapes_underscores_bold_code_fences_and_merged_links() {
    // Regression for Findings #6 and #10.
    let md = "\
# C#

## F#

### Trailing ##

Use **`cargo`** with _italic_, __bold__, foo_bar_baz, \\*literal\\*, ![img](https://example.com/a.png), and [hello **world**](https://macro.com).

````markdown
```rust
let x = 1;
```
````";

    let doc = LexicalDocument::from_markdown(md);
    assert_eq!(doc.blocks[0].plain_text(), "C#");
    assert_eq!(doc.blocks[1].plain_text(), "F#");
    assert_eq!(doc.blocks[2].plain_text(), "Trailing");

    let LexicalBlock::Paragraph { ref runs } = doc.blocks[3] else {
        panic!("expected paragraph");
    };
    assert!(
        runs.iter()
            .any(|r| r.text == "cargo" && r.format == (TextFormatMask::BOLD | TextFormatMask::CODE))
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "italic" && r.format == TextFormatMask::ITALIC)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "bold" && r.format == TextFormatMask::BOLD)
    );
    assert!(
        runs.iter()
            .any(|r| r.text.contains("foo_bar_baz") && r.format == TextFormatMask::NONE)
    );
    assert!(
        runs.iter()
            .any(|r| r.text.contains("*literal*") && r.format == TextFormatMask::NONE)
    );
    assert!(
        runs.iter()
            .any(|r| r.text.contains("![img](https://example.com/a.png)") && r.link_url.is_none())
    );

    // Adjacent runs sharing the same link_url merge into ONE Lexical link node (Finding #10).
    let json = doc.to_lexical_json();
    let para_children = json["root"]["children"][3]["children"]
        .as_array()
        .expect("para children");
    let link_nodes: Vec<_> = para_children
        .iter()
        .filter(|n| n["type"] == "link")
        .collect();
    assert_eq!(link_nodes.len(), 1);
    assert_eq!(link_nodes[0]["url"], "https://macro.com");
    assert_eq!(
        link_nodes[0]["children"]
            .as_array()
            .expect("link kids")
            .len(),
        2
    );

    // Code block containing triple backticks renders with a 4-backtick fence and round-trips!
    let rendered = doc.to_markdown();
    assert!(rendered.contains("**`cargo`**"));
    assert!(rendered.contains("````markdown\n```rust"));
    let reparsed = LexicalDocument::from_markdown(&rendered);
    assert_eq!(reparsed.blocks[4], doc.blocks[4]);
}

#[test]
fn markdown_backslash_before_multibyte_utf8_in_delimited_spans_never_panics() {
    // Regression for re-audit Finding #1: `\` followed by multi-byte UTF-8 chars inside `*...*` / `**...**`.
    let md = "*a\\é* and **\\—** and **\\🌍** and _x\\日_ and ~~\\ü~~";
    let doc = LexicalDocument::from_markdown(md);
    assert_eq!(doc.blocks.len(), 1);
    let LexicalBlock::Paragraph { ref runs } = doc.blocks[0] else {
        panic!("expected paragraph");
    };
    assert!(
        runs.iter()
            .any(|r| r.text == "a\\é" && r.format == TextFormatMask::ITALIC)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "\\—" && r.format == TextFormatMask::BOLD)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "\\🌍" && r.format == TextFormatMask::BOLD)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "x\\日" && r.format == TextFormatMask::ITALIC)
    );
    assert!(
        runs.iter()
            .any(|r| r.text == "\\ü" && r.format == TextFormatMask::STRIKETHROUGH)
    );
}
