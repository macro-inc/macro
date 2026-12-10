use super::*;
use crate::toolset::session_toolset;

fn properties(kind: CodeModeKind) -> Vec<String> {
    let tools = session_toolset(kind);
    let execute_code = tools.tools.get("ExecuteCode").unwrap();
    let mut names: Vec<String> = execute_code.input_schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    names.sort();
    names
}

#[test]
fn each_kind_lists_the_same_tools_with_its_own_execute_code() {
    for kind in [CodeModeKind::TypeScript, CodeModeKind::Permissions] {
        let names: Vec<_> = session_toolset(kind).tools.keys().cloned().collect();
        assert_eq!(names, ["DescribeCodeTools", "ExecuteCode", "ReadCodeDocs"]);
    }
    assert_eq!(
        properties(CodeModeKind::Permissions),
        [
            "acting_as",
            "execution_id",
            "module",
            "sdk",
            "timeout_ms",
            "turn_id"
        ]
    );
    assert_eq!(
        properties(CodeModeKind::TypeScript),
        [
            "acting_as",
            "execution_id",
            "revise",
            "source",
            "timeout_ms",
            "turn_id"
        ]
    );
    let tools = session_toolset(CodeModeKind::Permissions);
    let execute_code = tools.tools.get("ExecuteCode").unwrap();
    assert_eq!(
        execute_code.input_schema["required"],
        serde_json::json!(["acting_as", "turn_id", "sdk"])
    );
    assert_eq!(execute_code.input_schema["additionalProperties"], false);
    assert!(
        execute_code
            .description
            .contains("checks each against this agent's permissions")
    );
    assert!(execute_code.description.contains("PresentView schema"));
}

#[test]
fn a_call_written_for_the_other_kind_is_told_how_to_fix_it() {
    use CodeModeKind::{Permissions, TypeScript};
    let arguments = |keys: &[&str]| {
        keys.iter()
            .map(|key| ((*key).to_owned(), serde_json::json!("x")))
            .collect::<serde_json::Map<_, _>>()
    };
    // A TypeScript turn: its own calls, and an sdk program with no module
    // (a client that listed the tools while the flag was on) through the
    // permissions tool; anything with a module, or mixing shapes, refused.
    assert_eq!(
        execute_code_kind(TypeScript, &arguments(&["source"])),
        Ok(TypeScript)
    );
    assert_eq!(
        execute_code_kind(TypeScript, &arguments(&["revise"])),
        Ok(TypeScript)
    );
    assert_eq!(
        execute_code_kind(TypeScript, &arguments(&["sdk"])),
        Ok(Permissions)
    );
    let mut null_module = arguments(&["sdk"]);
    null_module.insert("module".into(), serde_json::Value::Null);
    assert_eq!(execute_code_kind(TypeScript, &null_module), Ok(Permissions));
    for refused in [
        &["sdk", "module"][..],
        &["module"],
        &["source", "module"],
        &["sdk", "source"],
        &["sdk", "revise"],
    ] {
        assert_eq!(
            execute_code_kind(TypeScript, &arguments(refused)),
            Err(TYPESCRIPT_ONLY_PROGRAM),
            "{refused:?}"
        );
    }
    // A permissions turn never takes a TypeScript call.
    assert_eq!(
        execute_code_kind(Permissions, &arguments(&["sdk", "module"])),
        Ok(Permissions)
    );
    for refused in [&["source"][..], &["revise"], &["sdk", "source"]] {
        assert_eq!(
            execute_code_kind(Permissions, &arguments(refused)),
            Err(PERMISSIONS_ONLY_PROGRAM),
            "{refused:?}"
        );
    }
}

mod analyzed;
mod flag_off;
mod language;
