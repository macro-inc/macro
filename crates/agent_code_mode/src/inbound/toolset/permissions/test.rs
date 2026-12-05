use super::*;
use crate::inbound::toolset::session_toolset;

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
    let arguments = |keys: &[&str]| {
        keys.iter()
            .map(|key| ((*key).to_owned(), serde_json::json!("x")))
            .collect::<serde_json::Map<_, _>>()
    };
    assert_eq!(
        refuse_other_shape(CodeModeKind::TypeScript, &arguments(&["sdk"])),
        Some(TYPESCRIPT_ONLY_PROGRAM)
    );
    assert_eq!(
        refuse_other_shape(CodeModeKind::TypeScript, &arguments(&["source", "module"])),
        Some(TYPESCRIPT_ONLY_PROGRAM)
    );
    assert_eq!(
        refuse_other_shape(CodeModeKind::Permissions, &arguments(&["revise"])),
        Some(PERMISSIONS_ONLY_PROGRAM)
    );
    assert_eq!(
        refuse_other_shape(CodeModeKind::TypeScript, &arguments(&["source"])),
        None
    );
    assert_eq!(
        refuse_other_shape(CodeModeKind::Permissions, &arguments(&["sdk", "module"])),
        None
    );
}

mod analyzed;
mod flag_off;
mod language;
