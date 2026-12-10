//! Section 8: every example program is accepted, its report is a snapshot,
//! and it agrees with the report comment written under it in the spec.

use std::collections::BTreeSet;

use agent_language::{Analysis, KindTable, SiteKind, analyze};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

/// The report as the snapshots show it: one line per site.
fn render(analysis: &Analysis) -> String {
    let mut out = String::new();

    for site in &analysis.calls {
        let hint = site.hint.map(|hint| hint.to_string()).unwrap_or_default();
        let kind = match site.kind {
            SiteKind::Request => "call",
            SiteKind::Free => "free",
        };
        let declared = site
            .declared_in
            .as_ref()
            .map(|class| format!(" <{class}>"))
            .unwrap_or_default();
        let line = format!(
            "{}:{} {kind} {} {hint}{declared}",
            site.line, site.col, site.key
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }

    for name in &analysis.module_functions {
        out.push_str(&format!("module {name}\n"));
    }

    out
}

/// The keys a report comment lists: `calls`, `free` and `module`.
struct Comment {
    calls: BTreeSet<String>,
    free: BTreeSet<String>,
    module: BTreeSet<String>,
}

fn parse_comment(text: &str) -> Comment {
    let mut comment = Comment {
        calls: BTreeSet::new(),
        free: BTreeSet::new(),
        module: BTreeSet::new(),
    };
    let mut section = "";

    for line in text.lines() {
        let body = line.trim_start_matches("//");
        let rest = if let Some(rest) = body.strip_prefix(" calls:") {
            section = "calls";
            rest
        } else if let Some(rest) = body.strip_prefix(" free:") {
            section = "free";
            rest
        } else if let Some(rest) = body.strip_prefix(" module:") {
            section = "module";
            rest
        } else if body.starts_with("  ") {
            body
        } else {
            section = "";
            body
        };

        for item in rest.split(',') {
            let word = item.split_whitespace().next().unwrap_or("");
            let is_key = (word.contains('.') || section == "module")
                && !word.is_empty()
                && word
                    .chars()
                    .all(|letter| letter.is_ascii_alphanumeric() || letter == '.');
            if !is_key {
                continue;
            }
            match section {
                "calls" => comment.calls.insert(word.to_string()),
                "free" => comment.free.insert(word.to_string()),
                "module" => comment.module.insert(word.to_string()),
                _ => false,
            };
        }
    }

    comment
}

fn check_example(number: u32, src: &str, report: &str) -> Analysis {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let analysis = match analyze(src, &table) {
        Ok(analysis) => analysis,
        Err(diagnostics) => {
            let rendered: Vec<String> = diagnostics.iter().map(|d| d.render(src)).collect();
            panic!("example {number} refused:\n{}", rendered.join("\n"));
        }
    };

    let comment = parse_comment(report);
    if number == 10 {
        // The comment lists some classes and says "every other class that has one".
        assert!(
            comment.calls.is_subset(&analysis.methods),
            "{:?}",
            analysis.methods
        );
    } else {
        assert_eq!(analysis.methods, comment.calls, "example {number} calls");
        assert_eq!(analysis.free, comment.free, "example {number} free");
    }
    assert_eq!(
        analysis.module_functions, comment.module,
        "example {number} module"
    );

    analysis
}

/// The same example against the table generated from the SDK this build
/// bundles: its report is snapshotted, and must equal the fixture's.
fn check_embedded(number: u32, src: &str, fixture: &Analysis) -> Analysis {
    let table = sdk_catalog::embedded().unwrap();
    let analysis = match analyze(src, table) {
        Ok(analysis) => analysis,
        Err(diagnostics) => {
            let rendered: Vec<String> = diagnostics.iter().map(|d| d.render(src)).collect();
            panic!(
                "example {number} refused with the embedded table:\n{}",
                rendered.join("\n")
            );
        }
    };
    assert_eq!(
        render(&analysis),
        render(fixture),
        "example {number}: embedded and fixture reports differ"
    );
    analysis
}

macro_rules! example {
    ($test:ident, $number:literal, $file:literal) => {
        #[test]
        fn $test() {
            let src = include_str!(concat!("fixtures/examples/", $file, ".ts"));
            let report = include_str!(concat!("fixtures/examples/", $file, ".report"));
            let analysis = check_example($number, src, report);
            insta::assert_snapshot!(render(&analysis));

            let embedded = check_embedded($number, src, &analysis);
            insta::assert_snapshot!(concat!(stringify!($test), "_embedded"), render(&embedded));
        }
    };
}

example!(example_01_list_and_update_tasks, 1, "example01");
example!(example_02_check_then_create, 2, "example02");
example!(example_03_read_documents, 3, "example03");
example!(example_04_send_a_message_with_a_mention, 4, "example04");
example!(example_05_fan_out_with_a_typed_helper, 5, "example05");
example!(example_06_drafts_with_a_module, 6, "example06");
example!(example_07_render_a_canvas, 7, "example07");
example!(example_08_present_a_view, 8, "example08");
example!(example_09_module_then_write_and_share, 9, "example09");
example!(example_10_search_across_kinds, 10, "example10");
example!(example_11_task_with_assignee_and_due_date, 11, "example11");
example!(example_12_routine, 12, "example12");
example!(
    example_13_edit_documents_and_report_failures,
    13,
    "example13"
);
example!(example_14_one_helper_for_two_classes, 14, "example14");
example!(example_15_share_a_document, 15, "example15");
example!(example_16_count_with_a_map, 16, "example16");

#[test]
fn example_10_reports_content_of_every_hit_class_that_has_it() {
    let src = include_str!("fixtures/examples/example10.ts");
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    let analysis = analyze(src, &table).unwrap();

    let content: BTreeSet<&str> = analysis
        .methods
        .iter()
        .filter(|key| key.ends_with(".content"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        content,
        BTreeSet::from([
            "Artifact.content",
            "Document.content",
            "Message.content",
            "Spreadsheet.content",
            "Task.content"
        ])
    );
}
