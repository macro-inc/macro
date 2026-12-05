use super::*;

fn properties(kind: CodeModeKind) -> Vec<String> {
    let tools = user_session_toolset(kind);
    let mut names: Vec<String> = tools.tools["ExecuteCode"].input_schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    names.sort();
    names
}

#[test]
fn a_managed_permissions_run_lists_an_execute_code_that_takes_sdk() {
    assert_eq!(
        properties(CodeModeKind::Permissions),
        ["module", "sdk", "timeout_ms"]
    );
    assert_eq!(
        properties(CodeModeKind::TypeScript),
        ["revise", "source", "timeout_ms"]
    );
    for kind in [CodeModeKind::TypeScript, CodeModeKind::Permissions] {
        let names: Vec<_> = user_session_toolset(kind).tools.keys().cloned().collect();
        assert_eq!(names, ["DescribeCodeTools", "ExecuteCode", "ReadCodeDocs"]);
    }
}
