//! Per-rule tests of section 3.3: for every K-rule, programs it accepts (with
//! their report) and near misses it refuses, whose rendered diagnostics are
//! snapshots. The coverage test checks every rule and every analyzer code
//! has a case.

#[path = "rules/bindings.rs"]
mod bindings;
#[path = "rules/calls.rs"]
mod calls;
#[path = "rules/functions.rs"]
mod functions;
#[path = "rules/literals.rs"]
mod literals;
#[path = "rules/members.rs"]
mod members;
#[path = "rules/statements.rs"]
mod statements;

use std::collections::BTreeSet;

use agent_language::analyze::{ANALYZER_CODES, RULES};
use agent_language::{ErrorCode, KindTable, analyze};

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");
const MINIMAL_TABLE: &str = include_str!("fixtures/tables/minimal.json");

/// Names every case may use (with the SDK table).
const PRELUDE: &str = "
  const task = macro.tasks.byId('t-1');
  const channel = macro.channels.byId('c-1');
  const tasks = [task, macro.tasks.byId('t-2')];
  const channels = [channel, macro.channels.byId('c-2')];
  const ids = ['a', 'b'];
  const id = 'a';
  const flag = ids.length > 1;
";

/// What a case expects.
pub enum Expect {
    /// Accepted, with exactly these request-making keys.
    Accepted(&'static [&'static str]),
    /// Refused, the first diagnostic having this code.
    Refused(ErrorCode),
}

/// The table a case runs against.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Table {
    /// The SDK fixture, with the prelude.
    Sdk,
    /// A minimal table whose context has only `macro`, without the prelude;
    /// `main` takes `{ macro, module }`.
    Minimal,
    /// The minimal table, with `main` also taking `session`, which it lacks.
    MinimalWithSession,
}

/// One program for one rule.
pub struct Case {
    pub rule: &'static str,
    pub name: &'static str,
    /// Top-level declarations before `main`.
    pub helpers: &'static str,
    /// Statements inside `main`.
    pub body: &'static str,
    pub table: Table,
    pub expect: Expect,
}

/// An accepted program with the SDK table.
pub const fn accept(
    rule: &'static str,
    name: &'static str,
    helpers: &'static str,
    body: &'static str,
    keys: &'static [&'static str],
) -> Case {
    Case {
        rule,
        name,
        helpers,
        body,
        table: Table::Sdk,
        expect: Expect::Accepted(keys),
    }
}

/// A near miss with the SDK table.
pub const fn refuse(
    rule: &'static str,
    name: &'static str,
    helpers: &'static str,
    body: &'static str,
    code: ErrorCode,
) -> Case {
    Case {
        rule,
        name,
        helpers,
        body,
        table: Table::Sdk,
        expect: Expect::Refused(code),
    }
}

fn program(case: &Case) -> String {
    let (prelude, context) = match case.table {
        Table::Sdk => (PRELUDE, "macro, session, execution, module"),
        Table::Minimal => ("\n", "macro, module"),
        Table::MinimalWithSession => ("\n", "macro, session"),
    };
    format!(
        "{}\nexport async function main({{ {context} }}: CodeContext) {{{prelude}  {}\n  return {{ data: null }};\n}}\n",
        case.helpers, case.body
    )
}

fn run(cases: &[Case]) {
    let sdk = KindTable::from_json(SDK_TABLE).unwrap();
    let minimal = KindTable::from_json(MINIMAL_TABLE).unwrap();

    for case in cases {
        let src = program(case);
        let table = match case.table {
            Table::Sdk => &sdk,
            Table::Minimal | Table::MinimalWithSession => &minimal,
        };
        let result = analyze(&src, table);

        match (&case.expect, result) {
            (Expect::Accepted(expected), Ok(analysis)) => {
                let expected: BTreeSet<String> =
                    expected.iter().map(|key| key.to_string()).collect();
                assert_eq!(analysis.methods, expected, "{} {}", case.rule, case.name);
            }
            (Expect::Accepted(_), Err(diagnostics)) => {
                let rendered: Vec<String> = diagnostics.iter().map(|d| d.render(&src)).collect();
                panic!(
                    "{} {} refused:\n{}\n{src}",
                    case.rule,
                    case.name,
                    rendered.join("\n")
                );
            }
            (Expect::Refused(code), Ok(_)) => {
                panic!(
                    "{} {} accepted, expected {code}\n{src}",
                    case.rule, case.name
                );
            }
            (Expect::Refused(code), Err(diagnostics)) => {
                let first = diagnostics.first().map(|d| d.code);
                let rendered: String = diagnostics.iter().map(|d| d.render(&src)).collect();
                assert_eq!(
                    first,
                    Some(*code),
                    "{} {}:\n{rendered}",
                    case.rule,
                    case.name
                );
                let snapshot = format!("{}__{}", case.rule, case.name);
                insta::assert_snapshot!(snapshot, rendered);
            }
        }
    }
}

#[test]
fn bindings_rules() {
    run(bindings::CASES);
}

#[test]
fn literal_rules() {
    run(literals::CASES);
}

#[test]
fn member_rules() {
    run(members::CASES);
}

#[test]
fn call_rules() {
    run(calls::CASES);
}

#[test]
fn function_rules() {
    run(functions::CASES);
}

#[test]
fn statement_rules() {
    run(statements::CASES);
}

#[test]
fn mutation_gaps() {
    run(statements::GAPS);
    run(calls::GAPS);
}

/// Rules with no program to refuse: every literal has a kind.
const NO_NEAR_MISS: [&str; 1] = ["K-LIT"];

#[test]
fn every_rule_and_every_analyzer_code_has_a_case() {
    let all: Vec<&Case> = [
        bindings::CASES,
        literals::CASES,
        members::CASES,
        calls::CASES,
        functions::CASES,
        statements::CASES,
        statements::GAPS,
        calls::GAPS,
    ]
    .iter()
    .flat_map(|cases| cases.iter())
    .collect();

    for rule in RULES {
        let accepted = all
            .iter()
            .any(|case| case.rule == *rule && matches!(case.expect, Expect::Accepted(_)));
        let refused = all
            .iter()
            .any(|case| case.rule == *rule && matches!(case.expect, Expect::Refused(_)));
        assert!(accepted, "{rule} has no accepted program");
        assert!(
            refused || NO_NEAR_MISS.contains(rule),
            "{rule} has no near miss"
        );
    }

    for code in ANALYZER_CODES {
        let covered = all
            .iter()
            .any(|case| matches!(case.expect, Expect::Refused(expected) if expected == *code));
        assert!(covered, "{code} has no case");
    }

    for case in &all {
        assert!(RULES.contains(&case.rule), "{} is not a rule", case.rule);
    }
}

#[test]
fn every_rule_case_file_marks_its_rules_and_every_analyzer_code_has_a_snapshot() {
    let sources = [
        include_str!("rules/bindings.rs"),
        include_str!("rules/literals.rs"),
        include_str!("rules/members.rs"),
        include_str!("rules/calls.rs"),
        include_str!("rules/functions.rs"),
        include_str!("rules/statements.rs"),
    ]
    .concat();

    for rule in RULES {
        assert!(
            sources.contains(&format!("// rule: {rule}\n")),
            "{rule} has no `// rule:` marker"
        );
    }

    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/snapshots");
    let mut snapshots = String::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        snapshots.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    for code in ANALYZER_CODES {
        assert!(
            snapshots.contains(&format!("error[{code}]")),
            "{code} has no snapshot"
        );
    }
}

#[test]
fn every_code_is_reported_by_the_parser_or_the_analyzer() {
    for code in ErrorCode::ALL {
        assert!(
            ErrorCode::PARSER.contains(code) || ANALYZER_CODES.contains(code),
            "{code} is reported by neither"
        );
    }
}
